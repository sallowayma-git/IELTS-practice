import { onBeforeUnmount } from 'vue'
import { getDraft, newIdempotencyKey, saveDraft as persistDraft } from '@/api/writing-repository.js'
import { writingTopicModeToAttemptMode } from '@/api/writing-mode.js'
import { useActiveTime } from './useActiveTime.js'
import { useDraftSaveQueue } from '@/modules/reading-unified/composables/useDraftSaveQueue.js'

const VALID_TASK_TYPES = new Set(['task1', 'task2'])
const VALID_TOPIC_MODES = new Set(['free', 'bank'])

export function useDraft(draftId, getSnapshot = null, options = {}) {
    const explicitAttemptId = String(options.attemptId || '').trim()
    const attemptId = explicitAttemptId || `compose-${draftId || 'writing'}`
    let lastSnapshot = null
    let lastPersistedDraft = null
    let lastPersistedSignature = ''
    let pendingSnapshot = null
    // Autosave stays off until the stored draft has been read successfully once.
    // A pending or failed load must never let an empty editor overwrite it.
    let hydrated = false
    // A stored draft that the learner has not yet chosen to recover or discard.
    // Text typed in the meantime stays in the editor; nothing is written over it.
    let held = false
    const activeTime = useActiveTime()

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

    async function saveDraft(override = null, expectedDraft = null) {
        const payload = snapshot(override)
        const metadata = {
            task_type: payload.task_type,
            topic_mode: payload.topic_mode,
            topic_id: payload.topic_id,
            topic_text: payload.topic_text,
            category: payload.category
        }
        // Nothing written yet and another topic: the time so far was not for this one.
        const sameTopic = ['task_type', 'topic_id', 'topic_text'].every((key) => lastSnapshot?.[key] === payload[key])
        if (lastSnapshot && !sameTopic && !lastSnapshot.content.trim()) activeTime.reset()
        const { draft } = await persistDraft({
            attemptId,
            mode: writingTopicModeToAttemptMode(payload.topic_mode),
            assetId: payload.topic_id === null ? null : String(payload.topic_id),
            contentText: payload.content,
            promptSnapshot: JSON.stringify(metadata),
            chartFacts: payload.chart_facts,
            taskType: payload.task_type,
            useCurrentCatalogChart: payload.task_type === 'task1' && payload.topic_mode === 'bank' && payload.topic_id !== null,
            durationMs: expectedDraft ? 0 : activeTime.read(),
            expectedDraft,
            idempotencyKey: newIdempotencyKey('compose-draft')
        })
        lastPersistedDraft = draft
        lastSnapshot = { ...payload, last_saved: draft?.updatedAt || draft?.updated_at || null }
        lastPersistedSignature = signature(lastSnapshot)
        return hasMeaningfulContent(lastSnapshot) ? lastSnapshot : null
    }

    const queue = useDraftSaveQueue(async () => {
        const pending = pendingSnapshot
        if (pending && signature(pending) !== lastPersistedSignature) await saveDraft(pending)
        if (pendingSnapshot === pending) pendingSnapshot = null
    }, 500)

    function scheduleSave(override = null) {
        pendingSnapshot = snapshot(override)
        if (hydrated && !held) queue.schedule()
    }

    function flushScheduled() {
        if (!hydrated || held) return Promise.resolve(!pendingSnapshot)
        return queue.flush()
    }

    async function prepareSubmission() {
        if (!hydrated || held) return null
        scheduleSave()
        if (!await flushScheduled() || pendingSnapshot || signature(snapshot()) !== lastPersistedSignature) return null
        return lastPersistedDraft
    }

    // Edits made before the stored draft was read are written once it is read,
    // unless that draft is meaningful and awaits the learner's choice.
    function releaseAutoSave() {
        held = false
        if (hydrated && pendingSnapshot) queue.schedule()
    }

    async function loadDraft({ hold = false } = {}) {
        const { draft } = await getDraft(attemptId)
        hydrated = true
        lastPersistedDraft = draft
        if (!draft) {
            lastSnapshot = null
            lastPersistedSignature = ''
            if (hold) held = false
            if (pendingSnapshot && !held) queue.schedule()
            return null
        }
        activeTime.reset(draft.durationMs)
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
        lastSnapshot = payload
        lastPersistedSignature = signature(payload)
        const meaningful = hasMeaningfulContent(payload)
        if (hold) held = meaningful
        if (pendingSnapshot && !held) queue.schedule()
        return meaningful ? payload : null
    }

    async function saveBlankDraft(expectedDraft) {
        const scope = lastSnapshot || snapshot()
        await saveDraft(normalizeDraft({
            task_type: scope.task_type,
            topic_mode: scope.topic_mode,
            topic_id: scope.topic_id
        }), expectedDraft)
        activeTime.reset()
    }

    async function clearDraft() {
        stopAutoSave()
        await queue.flush()
        await saveBlankDraft(lastPersistedDraft)
    }

    async function clearSubmittedDraft(expectedDraft) {
        // A resumed attempt is itself the submitted record. Only the separate
        // scratch slot is eligible for cleanup, without cancelling newer edits.
        if (explicitAttemptId || !expectedDraft || lastPersistedDraft !== expectedDraft || pendingSnapshot) return
        if (signature(snapshot()) !== lastPersistedSignature) {
            scheduleSave()
            return
        }
        await saveBlankDraft(expectedDraft)
    }

    async function hasDraft(options) {
        return (await loadDraft(options)) !== null
    }

    function stopAutoSave() {
        pendingSnapshot = null
        queue.reset()
    }

    onBeforeUnmount(() => {
        stopAutoSave()
    })

    return {
        activeTime,
        flushScheduled,
        saveError: queue.error,
        scheduleSave,
        prepareSubmission,
        loadDraft,
        clearDraft,
        clearSubmittedDraft,
        hasDraft,
        releaseAutoSave,
        stopAutoSave
    }
}
