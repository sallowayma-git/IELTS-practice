import { onBeforeUnmount } from 'vue'
import { getDraft, newIdempotencyKey, saveDraft as persistDraft } from '@/api/writing-repository.js'
import { writingTopicModeToAttemptMode } from '@/api/writing-mode.js'

const VALID_TASK_TYPES = new Set(['task1', 'task2'])
const VALID_TOPIC_MODES = new Set(['free', 'bank'])

export function useDraft(draftId, getSnapshot = null, options = {}) {
    const explicitAttemptId = String(options.attemptId || '').trim()
    const attemptId = explicitAttemptId || `compose-${draftId || 'writing'}`
    let saveTimeout = null
    let lastSnapshot = null
    let lastPersistedSignature = ''
    let saveGeneration = 0
    // Autosave stays off until the stored draft has been read successfully once.
    // A pending or failed load must never let an empty editor overwrite it.
    let hydrated = false

    function normalizeDraft(raw = {}) {
        const rawTopicId = raw.topic_id ?? raw.topicId
        const topicId = rawTopicId === null || rawTopicId === undefined
            ? null
            : String(rawTopicId).trim() || null
        const taskType = raw.task_type || raw.taskType
        const topicMode = raw.topic_mode || raw.topicMode
        return {
            task_type: VALID_TASK_TYPES.has(taskType) ? taskType : 'task2',
            topic_mode: VALID_TOPIC_MODES.has(topicMode) ? topicMode : 'free',
            // Topic IDs are opaque strings (for example topic-UUID), not a
            // frontend numeric primary key. Number() turns valid IDs into NaN.
            topic_id: topicId,
            topic_text: typeof raw.topic_text === 'string' ? raw.topic_text : '',
            chart_facts: typeof raw.chart_facts === 'string' ? raw.chart_facts : '',
            category: typeof raw.category === 'string' ? raw.category : '',
            content: typeof raw.content === 'string' ? raw.content : '',
            word_count: Number.isFinite(Number(raw.word_count)) ? Number(raw.word_count) : 0,
            last_saved: raw.last_saved || null
        }
    }

    function signature(payload) {
        return JSON.stringify({ ...payload, last_saved: undefined })
    }

    function hasMeaningfulContent(payload) {
        return !!payload && (
            payload.content.trim().length > 0 ||
            payload.topic_text.trim().length > 0 ||
            payload.chart_facts.trim().length > 0 ||
            payload.category.trim().length > 0
        )
    }

    function isDraftOverride(value) {
        // Template handlers like @click="scheduleSave" pass a DOM Event; only a
        // plain draft object may replace the live editor snapshot.
        return !!value && Object.getPrototypeOf(value) === Object.prototype
    }

    function snapshot(override = null) {
        if (isDraftOverride(override)) return normalizeDraft(override)
        if (typeof getSnapshot === 'function') return normalizeDraft(getSnapshot())
        return normalizeDraft(lastSnapshot || {})
    }

    async function saveDraft(override = null) {
        const payload = snapshot(override)
        const metadata = {
            task_type: payload.task_type,
            topic_mode: payload.topic_mode,
            topic_id: payload.topic_id,
            topic_text: payload.topic_text,
            category: payload.category
        }
        const { draft } = await persistDraft({
            attemptId,
            mode: writingTopicModeToAttemptMode(payload.topic_mode),
            assetId: payload.topic_id === null ? null : String(payload.topic_id),
            contentText: payload.content,
            promptSnapshot: JSON.stringify(metadata),
            chartFacts: payload.chart_facts,
            taskType: payload.task_type,
            useCurrentCatalogChart: payload.task_type === 'task1' && payload.topic_mode === 'bank' && payload.topic_id !== null,
            idempotencyKey: newIdempotencyKey('compose-draft')
        })
        lastSnapshot = { ...payload, last_saved: draft?.updatedAt || draft?.updated_at || null }
        lastPersistedSignature = signature(lastSnapshot)
        return hasMeaningfulContent(lastSnapshot) ? lastSnapshot : null
    }

    function scheduleSave(override = null, delay = 500) {
        lastSnapshot = snapshot(override)
        if (saveTimeout) clearTimeout(saveTimeout)
        const generation = saveGeneration
        saveTimeout = setTimeout(() => {
            saveTimeout = null
            if (generation !== saveGeneration || !hydrated) return
            void saveDraft(lastSnapshot).catch((error) => console.error('[Draft] SQLite save failed:', error))
        }, delay)
    }

    async function loadDraft() {
        const { draft } = await getDraft(attemptId)
        hydrated = true
        if (!draft) return null
        const promptSnapshot = draft.promptSnapshot ?? draft.prompt_snapshot ?? ''
        let metadata = {}
        try {
            metadata = JSON.parse(promptSnapshot) ?? {}
        } catch {
            // Submitted drafts store a plain prompt rather than editor metadata.
        }
        const payload = normalizeDraft({
            ...metadata,
            task_type: metadata.task_type ?? metadata.taskType ?? draft.taskType ?? draft.task_type,
            topic_mode: metadata.topic_mode ?? metadata.topicMode
                ?? (draft.mode === 'freeform' ? 'free' : draft.mode),
            topic_id: metadata.topic_id ?? metadata.topicId ?? draft.assetId ?? draft.asset_id,
            topic_text: metadata.topic_text ?? promptSnapshot,
            chart_facts: draft.chartFacts ?? draft.chart_facts ?? '',
            content: draft.contentText || draft.content_text || '',
            word_count: draft.wordCount ?? draft.word_count,
            last_saved: draft.updatedAt || draft.updated_at || null
        })
        if (!hasMeaningfulContent(payload)) return null
        lastSnapshot = payload
        lastPersistedSignature = signature(payload)
        return payload
    }

    async function clearDraft() {
        saveGeneration += 1
        if (saveTimeout) clearTimeout(saveTimeout)
        saveTimeout = null
        // The backend pins a draft attempt to its mode/topic, so the blank
        // draft must keep that scope or the write is rejected.
        const scope = snapshot()
        lastSnapshot = null
        lastPersistedSignature = ''
        await saveDraft(normalizeDraft({
            task_type: scope.task_type,
            topic_mode: scope.topic_mode,
            topic_id: scope.topic_id
        }))
    }

    async function hasDraft() {
        return (await loadDraft()) !== null
    }

    function stopAutoSave() {
        saveGeneration += 1
        if (saveTimeout) clearTimeout(saveTimeout)
        saveTimeout = null
    }

    onBeforeUnmount(() => {
        if (hydrated && lastSnapshot && signature(lastSnapshot) !== lastPersistedSignature) {
            void saveDraft(lastSnapshot).catch((error) => console.error('[Draft] final SQLite save failed:', error))
        }
        stopAutoSave()
    })

    return {
        saveDraft,
        scheduleSave,
        loadDraft,
        clearDraft,
        discardDraft: clearDraft,
        hasDraft,
        stopAutoSave
    }
}
