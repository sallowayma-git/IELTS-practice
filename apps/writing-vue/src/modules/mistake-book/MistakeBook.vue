<template>
  <section class="mistake-book" :aria-label="t('history.mistake-book')" data-mistake-book>
    <div ref="sentinel" class="mistake-book__sentinel" aria-hidden="true"></div>
    <div class="mistake-book__bar" data-tour="history-mistake-bar" :class="{ 'is-stuck': stuck, 'is-folded': compact && !filtersOpen, 'is-open': compact && filtersOpen }">
      <div class="mistake-book__bar-row">
        <nav class="segmented mistake-book__views" :aria-label="t('history.mistake-book-view')">
          <RouterLink v-slot="{ href, navigate }" :to="viewLocation('overview')" custom>
            <a class="segmented-item" :class="{ 'is-active': !listeningFills }" data-mistake-view="overview"
              :href="href" :aria-current="!listeningFills ? 'page' : undefined" @click="navigate">{{ t('history.overview') }}</a>
          </RouterLink>
          <RouterLink v-slot="{ href, navigate }" :to="viewLocation('listening-fills')" custom>
            <a class="segmented-item" :class="{ 'is-active': listeningFills }" data-mistake-view="listening-fills"
              :href="href" :aria-current="listeningFills ? 'page' : undefined" @click="navigate">{{ t('history.listening-fill-in-mistakes') }}</a>
          </RouterLink>
        </nav>
        <button v-if="compact" class="btn btn-secondary btn-sm mistake-book__toggle" type="button" data-mistake-filters
          :aria-expanded="filtersOpen ? 'true' : 'false'" @click="filtersOpen = !filtersOpen">
          {{ t('history.filters') }}<template v-if="activeFilters">（{{ activeFilters }}）</template>
        </button>
        <div class="mistake-book__fields">
          <label class="field"><span class="field-label">{{ t('history.from-date') }}</span>
            <input class="input" type="date" :value="filters.start" :max="filters.end || undefined" @change="setFilter('start', $event.target.value)" />
          </label>
          <label class="field"><span class="field-label">{{ t('history.end-date') }}</span>
            <input class="input" type="date" :value="filters.end" :min="filters.start || undefined" @change="setFilter('end', $event.target.value)" />
          </label>
          <label v-if="!listeningFills" class="field"><span class="field-label">{{ t('history.subject') }}</span>
            <select class="select" :value="filters.activity" @change="setFilter('activity', $event.target.value)">
              <option value="">{{ t('history.all-subjects') }}</option>
              <option v-for="(label, id) in SUBJECTS" :key="id" :value="id">{{ label }}</option>
            </select>
          </label>
          <label class="field"><span class="field-label">{{ t('history.question-type') }}</span>
            <select class="select" :value="filters.kind" @change="setFilter('kind', $event.target.value)">
              <option value="">{{ t('history.all-question-types') }}</option>
              <option v-if="filters.kind && !scope.kinds.some(([id]) => id === filters.kind)" :value="filters.kind">{{ t('history.selected-question-type') }}</option>
              <option v-for="[id, label] in scope.kinds" :key="id" :value="id">{{ filters.activity ? label : `${SUBJECTS[id.split(':')[0]]} · ${label}` }}</option>
            </select>
          </label>
        </div>
      </div>
      <div class="mistake-book__bar-row">
        <p v-if="listeningFills" class="section-meta mistake-book__count" role="status">{{ t(scope.total === 1 ? 'history.fills-count-one' : 'history.fills-counts', { total: scope.total }) }}<span v-if="filters.reason">{{ t('history.matched-fills', { count: scope.rows.length }) }}</span></p>
        <p v-else class="section-meta mistake-book__count" role="status">{{ t(scope.total === 1 ? 'history.incorrect-question-one' : 'history.incorrect-question-count', { count: scope.total }) }} · {{ t(scope.attempts === 1 ? 'history.wrong-answer-one' : 'history.wrong-answer-count', { count: scope.attempts }) }}<span v-if="filters.reason">{{ t('history.matched-counts', { count: scope.rows.length }) }}</span></p>
        <div class="mistake-book__categories" role="group" :aria-label="t('history.filter-by-primary-reason')">
          <button class="btn btn-secondary btn-sm" type="button" :aria-pressed="!filters.reason" @click="setFilter('reason', '')">{{ t('history.all') }}</button>
          <button v-for="category in scope.categories" :key="category.id" class="btn btn-secondary btn-sm" type="button"
            :aria-pressed="filters.reason === category.id" @click="setFilter('reason', filters.reason === category.id ? '' : category.id)">
            {{ category.label }} · {{ category.count }} {{ listeningFills ? t('reading.attempts-2') : t('history.questions') }}（{{ percent(category.ratio) }}）
          </button>
          <button class="btn btn-ghost btn-sm" type="button" data-tour="history-manage-reasons" :disabled="loading || Boolean(error)" @click="openReasons">{{ t('history.manage-reasons') }}</button>
        </div>
        <div class="mistake-book__actions">
          <button v-if="Object.values(routeFilters).some(Boolean)" class="btn btn-ghost btn-sm" type="button" @click="clearFilters">{{ t('history.clear-filters') }}</button>
          <button v-if="!listeningFills" data-tour="history-copy-results" class="btn btn-secondary btn-sm" type="button" :disabled="!scope.rows.length || copying || loading" @click="copyAll">{{ t('history.copy-filtered-results') }}</button>
        </div>
      </div>
    </div>

    <div v-if="!detailOpen && (notice || copying)" class="mistake-book__notice inline-message" :class="`inline-message-${notice?.type || 'info'}`" role="status">
      {{ copying ? t('history.gathering-question-material') : notice.text }}
      <textarea v-if="copyFallback && !copying" class="input" rows="4" readonly :value="copyFallback" :aria-label="t('history.markdown-to-copy-manually')" @focus="$event.target.select()" />
      <button v-if="notice && !copying" class="btn btn-ghost btn-sm" type="button" @click="clearNotice">{{ t('history.dismiss-message') }}</button>
    </div>

    <p v-if="loading" class="section-meta" role="status">{{ t('history.loading-mistakes') }}</p>
    <div v-else-if="error" class="inline-message inline-message-error" role="alert">
      {{ error }} <button class="btn btn-secondary btn-sm" type="button" @click="fetchBook">{{ t('history.retry') }}</button>
    </div>
    <p v-else-if="!scope.rows.length" class="card" role="status">
      {{ listeningFills ? (occurrences.length ? t('history.no-listening-fill-in-mistakes-match') : t('history.incorrect-fill-in-answers-from-submitted'))
        : (occurrences.length ? t('history.no-mistakes-match-these-filters') : t('history.incorrect-answers-from-submitted-practice-appear')) }}
    </p>
    <template v-else>
      <ul class="mistake-book__list" :aria-label="listeningFills ? t('history.filtered-listening-fill-in-mistakes') : t('history.filtered-mistakes')">
        <li v-for="row in visibleRows" :key="row.key">
          <button :ref="node => registerRow(row.key, node)" class="card mistake-book__row" type="button"
            :aria-pressed="selectedRow?.key === row.key" aria-haspopup="dialog" @click="selectOccurrence(row.current)">
            <span class="mistake-book__row-title">{{ row.current.title || t('history.unknown-passage') }} · {{ questionLabel(row.current, materials.get(occurrenceKey(row.current))) }}</span>
            <template v-if="listeningFills">
              <span class="mistake-book__excerpt" data-listening-fill-answer>{{ t('history.your-answer-2') }} {{ answerText(row.current.answer) }}</span>
              <span class="section-meta">{{ formatMistakeTime(row.current.completedAt) }} · {{ kindLabel(row.current) }}</span>
            </template>
            <template v-else>
              <span v-if="materials.get(occurrenceKey(row.current))?.stem" class="mistake-book__excerpt">{{ materials.get(occurrenceKey(row.current)).stem }}</span>
              <span class="section-meta">{{ row.attempts.length }} {{ t('history.wrong-answers-2') }} {{ kindLabel(row.current) }}</span>
            </template>
            <span v-if="row.current.reasonIds.length" class="mistake-book__tags">
              <span v-for="id in row.current.reasonIds" :key="id">{{ reasonLabels.get(id) }}</span>
            </span>
            <span v-if="row.current.note" class="mistake-book__excerpt">{{ row.current.note }}</span>
          </button>
        </li>
      </ul>
      <nav v-if="totalPages > 1" class="mistake-book__pager" :aria-label="t('history.mistake-book-pagination')">
        <button class="btn btn-secondary btn-sm" type="button" :disabled="page <= 1" @click="setPage(page - 1)">{{ t('history.previous-page') }}</button>
        <span>{{ page }} / {{ totalPages }}</span>
        <button class="btn btn-secondary btn-sm" type="button" :disabled="page >= totalPages" @click="setPage(page + 1)">{{ t('history.next-page') }}</button>
      </nav>
    </template>

    <dialog ref="detailDialog" class="mistake-book__modal" aria-labelledby="mistake-detail-heading"
      @close="onDetailClose" @mousedown="modalPress = $event.target === $event.currentTarget" @click="onModalClick">
      <div v-if="detailOpen && (notice || copying)" class="mistake-book__notice inline-message" :class="`inline-message-${notice?.type || 'info'}`" role="status">
        {{ copying ? t('history.gathering-question-material') : notice.text }}
        <textarea v-if="copyFallback && !copying" class="input" rows="4" readonly :value="copyFallback" :aria-label="t('history.markdown-to-copy-manually')" @focus="$event.target.select()" />
        <button v-if="notice && !copying" class="btn btn-ghost btn-sm" type="button" @click="clearNotice">{{ t('history.dismiss-message') }}</button>
      </div>
      <MistakeDetail v-if="detailOpen" :occurrence="selected" :attempts="selectedRow.attempts" :reasons="reasons" :draft="draft" :listening-fill="listeningFills"
        :detail="materials.get(occurrenceKey(selected)) || null" :detail-loading="!materials.has(occurrenceKey(selected))" :review-to="reviewTo"
        :dirty="dirty" :busy="busy" :copying="copying" @close="detailDialog.close()" @attempt="switchAttempt" @retry="retryDetail"
        @reason="draft.reasonIds = $event" @note="draft.note = $event" @save="saveEntry(selected, draft)" @copy="copySelected" />
    </dialog>

    <dialog ref="reasonDialog" class="dialog dialog-sm mistake-book__reasons" aria-labelledby="mistake-reason-title" @close="resetReasonEditor">
      <h2 id="mistake-reason-title">{{ t('history.manage-reasons') }}</h2>
      <div v-if="confirmReason" class="inline-message inline-message-warning">
        {{ t('history.delete-reason-confirm', { reason: confirmReason.label }) }}
        <div class="mistake-book__actions">
          <button class="btn btn-danger btn-sm" type="button" :disabled="busy" @click="deleteReason(confirmReason.id)">{{ t('history.confirm-deletion') }}</button>
          <button class="btn btn-secondary btn-sm" type="button" :disabled="busy" @click="confirmReason = null">{{ t('reading.cancel') }}</button>
        </div>
      </div>
      <form class="mistake-book__reason-form" @submit.prevent="saveReason">
        <label class="field"><span class="field-label">{{ editingReasonId ? t('history.edit-reason-name') : t('history.new-reason') }}</span>
          <input ref="reasonInput" v-model.trim="reasonText" maxlength="60" class="input" required :disabled="busy" />
        </label>
        <ul v-if="reasons.length" class="mistake-book__reason-list">
          <li v-for="reason in reasons" :key="reason.id">
            <button type="button" :disabled="busy" :aria-label="t('history.edit', { p0: reason.label })"
              :aria-pressed="editingReasonId === reason.id" @click="editReason(reason)">{{ reason.label }}</button>
            <button type="button" :disabled="busy" :aria-label="t('history.delete', { p0: reason.label })"
              @click="confirmReason = reason">×</button>
          </li>
        </ul>
        <div class="mistake-book__actions">
          <button class="btn btn-primary btn-sm" type="submit" :disabled="busy || !reasonText">{{ editingReasonId ? t('history.save-name') : t('history.add-reason') }}</button>
          <button v-if="editingReasonId" class="btn btn-ghost btn-sm" type="button" :disabled="busy" @click="resetReasonEditor">{{ t('history.cancel-editing') }}</button>
          <button class="btn btn-secondary btn-sm" type="button" :disabled="busy" @click="reasonDialog.close()">{{ t('history.completed') }}</button>
        </div>
        <p v-if="reasonError" class="inline-message inline-message-error" role="alert">{{ reasonError }}</p>
      </form>
    </dialog>
  </section>
</template>

<script setup>
import { t, formatUiNumber, uiLocale } from '../../i18n/index.js'
import { computed, nextTick, onBeforeUnmount, onMounted, reactive, ref, shallowReactive, watch } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import { isJiufenAsset } from '@/api/jiufen.js'
import { isIdictationListeningPreview, isIdictationMaterial, isIdictationReading } from '@/api/idictation.js'
import { invokeData } from '@/api/tauri-bridge.js'
import MistakeDetail from './MistakeDetail.vue'
import { useDeviceSyncRefresh } from '@/composables/useDeviceSyncRefresh.js'
import { useCompactLayout } from '@/composables/useCompactLayout.js'
import { SUBJECTS, answerText, beginMistakeClipboardWrite, formatMistakeTime, kindLabel, mistakeMarkdown, mistakeScope, occurrenceKey, questionLabel } from './mistakeBook.js'

const props = defineProps({
  loadDetail: { type: Function, required: true },
  reviewLocation: { type: Function, required: true },
  listeningFills: Boolean
})

const FILTERS = { start: 'mistakeStart', end: 'mistakeEnd', activity: 'mistakeActivity', kind: 'mistakeKind', reason: 'mistakeReason' }
const SELECTION = { attempt: 'mistakeAttempt', question: 'mistakeQuestion' }
const PAGE_SIZE = 20
const percent = value => formatUiNumber(value, { style: 'percent', maximumFractionDigits: 1 })
const unavailable = () => ({ missingKey: 'history.the-source-material-could-not-be' })
const route = useRoute()
const router = useRouter()
const occurrences = ref([])
const reasons = ref([])
const loading = ref(false)
const error = ref('')
const busy = ref(false)
const notice = ref(null)
const copying = ref(false)
const copyFallback = ref('')
const materials = shallowReactive(new Map())
const pendingDetails = new Map()
const detailQueue = []
let runningDetails = 0
let active = true
const rowButtons = new Map()
const drafts = reactive(new Map())
const reasonDialog = ref(null)
const detailDialog = ref(null)
const sentinel = ref(null)
const stuck = ref(false)
let modalPress = false
let stickyObserver = null
const reasonInput = ref(null)
const editingReasonId = ref(null)
const reasonText = ref('')
const confirmReason = ref(null)
const reasonError = ref('')

function routeValue(key) {
  return typeof route.query[key] === 'string' ? route.query[key] : ''
}

const routeFilters = computed(() => Object.fromEntries(Object.entries(FILTERS).map(([filter, key]) => [filter, routeValue(key)])))
const filters = computed(() => props.listeningFills ? { ...routeFilters.value, activity: 'listening' } : routeFilters.value)
const reasonLabels = computed(() => new Map(reasons.value.map(reason => [reason.id, reason.label])))
// Small windows fold every filter behind one button that counts the ones in use.
const compact = useCompactLayout()
const filtersOpen = ref(false)
const activeFilters = computed(() => Object.entries(routeFilters.value)
  .filter(([filter, value]) => value && !(props.listeningFills && filter === 'activity')).length)
const scope = computed(() => mistakeScope(occurrences.value, reasonLabels.value, filters.value, { byOccurrence: props.listeningFills }))
const totalPages = computed(() => Math.max(1, Math.ceil(scope.value.rows.length / PAGE_SIZE)))
const page = computed(() => Math.min(totalPages.value, Math.max(1, Number.parseInt(routeValue('mistakePage'), 10) || 1)))
const visibleRows = computed(() => scope.value.rows.slice((page.value - 1) * PAGE_SIZE, page.value * PAGE_SIZE))

const selectedRow = computed(() => {
  const attemptId = routeValue(SELECTION.attempt)
  const questionId = routeValue(SELECTION.question)
  if (!attemptId || !questionId) return null
  return scope.value.rows.find(row => row.attempts.some(item => item.attemptId === attemptId && item.questionId === questionId)) || null
})
const selected = computed(() => selectedRow.value?.attempts.find(item => item.attemptId === routeValue(SELECTION.attempt) && item.questionId === routeValue(SELECTION.question)))
const draft = computed(() => selected.value ? drafts.get(occurrenceKey(selected.value)) : null)
const dirty = computed(() => draft.value && (draft.value.note !== selected.value.note || draft.value.reasonIds.length !== selected.value.reasonIds.length
  || draft.value.reasonIds.some(id => !selected.value.reasonIds.includes(id))))
const detailOpen = computed(() => Boolean(selected.value && draft.value))
const reviewTo = computed(() => selected.value ? props.reviewLocation(selected.value) : null)

watch(selected, occurrence => {
  if (!occurrence) return
  const key = occurrenceKey(occurrence)
  if (!drafts.has(key)) drafts.set(key, { note: occurrence.note || '', reasonIds: [...occurrence.reasonIds] })
  void fetchDetail(occurrence)
})

// The native dialog mirrors the route selection, so deep links and Back both work.
watch(detailOpen, async open => {
  await nextTick()
  const dialog = detailDialog.value
  if (!dialog) return
  if (open && !dialog.open) dialog.showModal()
  else if (!open && dialog.open) dialog.close()
}, { immediate: true, flush: 'post' })

watch(visibleRows, rows => {
  if (!props.listeningFills) void fetchDetails(rows.map(row => row.current).filter(isLocal))
})

function isLocal(occurrence) {
  const id = occurrence.assetId
  return !occurrence.onlineSuiteId && !isJiufenAsset(id) && !isIdictationReading(id)
    && !isIdictationListeningPreview(id) && !isIdictationMaterial(id)
}

function reasonLabel(ids) {
  return ids.map(id => reasonLabels.value.get(id)).filter(Boolean).join(' · ') || t('history.uncategorised')
}

function command(name, args) {
  return invokeData(name, args)
}

// `silent` refreshes in place for device sync: no loading state, and a failure keeps what is shown.
async function fetchBook({ silent = false } = {}) {
  if (!silent) {
    loading.value = true
    error.value = ''
  }
  try {
    const payload = await command('mistake_book_get', props.listeningFills ? { listeningFills: true } : undefined)
    refreshUntouchedDrafts(payload.occurrences)
    occurrences.value = payload.occurrences
    reasons.value = payload.reasons
  } catch (failure) {
    if (!silent) error.value = failure.message || t('history.could-not-load-the-mistake-book')
  } finally {
    if (!silent) loading.value = false
  }
}

// A draft the learner has not edited follows the stored entry; saving it must not revert a synced change.
function refreshUntouchedDrafts(next) {
  for (const [key, entry] of drafts) {
    const before = occurrences.value.find(item => occurrenceKey(item) === key)
    const after = next.find(item => occurrenceKey(item) === key)
    if (!before || !after) continue
    const untouched = entry.note === (before.note || '') && entry.reasonIds.length === before.reasonIds.length
      && entry.reasonIds.every(id => before.reasonIds.includes(id))
    if (untouched) drafts.set(key, { note: after.note || '', reasonIds: [...after.reasonIds] })
  }
}

function fetchDetail(occurrence) {
  if (!active) return Promise.resolve(unavailable())
  const key = occurrenceKey(occurrence)
  if (materials.has(key)) return Promise.resolve(materials.get(key))
  if (pendingDetails.has(key)) return pendingDetails.get(key)
  const pending = new Promise(resolve => detailQueue.push({ key, occurrence, resolve }))
  pendingDetails.set(key, pending)
  drainDetails()
  return pending
}

function drainDetails() {
  while (runningDetails < 6 && detailQueue.length) {
    const { key, occurrence, resolve } = detailQueue.shift()
    runningDetails++
    Promise.resolve().then(() => props.loadDetail(occurrence, { listeningFill: props.listeningFills }))
      .catch(unavailable)
      .then(detail => {
        materials.set(key, detail || unavailable())
        resolve(materials.get(key))
      }).finally(() => {
        pendingDetails.delete(key)
        runningDetails--
        drainDetails()
      })
  }
}

async function fetchDetails(items) {
  for (let index = 0; active && index < items.length; index += 6) {
    await Promise.all(items.slice(index, index + 6).map(fetchDetail))
  }
}

function retryDetail() {
  if (!selected.value) return
  materials.delete(occurrenceKey(selected.value))
  return fetchDetail(selected.value)
}

function viewLocation(view) {
  if ((view === 'listening-fills') === props.listeningFills) return { query: route.query }
  return { query: {
    ...route.query, mistakeView: view === 'listening-fills' ? view : undefined,
    [FILTERS.activity]: undefined, [FILTERS.kind]: undefined, [FILTERS.reason]: undefined,
    [SELECTION.attempt]: undefined, [SELECTION.question]: undefined, mistakePage: undefined
  } }
}

function replaceQuery(changes) {
  return router.replace({ query: { ...route.query, ...changes } })
}

function setFilter(filter, value) {
  const changes = { [FILTERS[filter]]: value || undefined, mistakePage: undefined, [SELECTION.attempt]: undefined, [SELECTION.question]: undefined }
  if (filter === 'activity') changes[FILTERS.kind] = undefined
  return replaceQuery(changes)
}

function clearFilters() {
  return replaceQuery(Object.fromEntries([...Object.values(FILTERS), ...Object.values(SELECTION), 'mistakePage'].map(key => [key, undefined])))
}

function setPage(number) {
  return replaceQuery({ mistakePage: number > 1 ? String(number) : undefined, [SELECTION.attempt]: undefined, [SELECTION.question]: undefined })
}

async function selectOccurrence(occurrence) {
  const selection = { [SELECTION.attempt]: occurrence.attemptId, [SELECTION.question]: occurrence.questionId }
  if (props.listeningFills && !selected.value) await router.push({ query: { ...route.query, ...selection } })
  else await replaceQuery(selection)
}

function registerRow(key, element) {
  if (element) rowButtons.set(key, element)
  else rowButtons.delete(key)
}

function switchAttempt(key) {
  const occurrence = selectedRow.value?.attempts.find(item => occurrenceKey(item) === key)
  if (occurrence) return selectOccurrence(occurrence)
}

// Esc, the close button and a backdrop click all end here via the dialog's close event.
async function onDetailClose() {
  const key = selectedRow.value?.key
  if (!key) return
  await replaceQuery({ [SELECTION.attempt]: undefined, [SELECTION.question]: undefined })
  await nextTick()
  rowButtons.get(key)?.focus()
}

// Only a press that started and ended on the backdrop closes; text selection drags must not.
function onModalClick(event) {
  if (modalPress && event.target === event.currentTarget) detailDialog.value.close()
  modalPress = false
}

function clearNotice() {
  notice.value = null
  copyFallback.value = ''
}

async function saveEntry(occurrence, values) {
  if (!occurrence || busy.value) return
  const key = occurrenceKey(occurrence)
  clearNotice()
  busy.value = true
  const cmd = { attemptId: occurrence.attemptId, questionId: occurrence.questionId, reasonIds: values.reasonIds, note: values.note.trim() }
  try {
    await command('mistake_book_save_entry', { cmd })
    const saved = occurrences.value.find(item => occurrenceKey(item) === key)
    if (saved) Object.assign(saved, { reasonIds: cmd.reasonIds, note: cmd.note })
    drafts.delete(key)
    if (selected.value && occurrenceKey(selected.value) === key) drafts.set(key, { reasonIds: cmd.reasonIds, note: cmd.note })
    notice.value = { type: 'success', text: t('history.saved-the-reason-and-note') }
  } catch (failure) {
    notice.value = { type: 'error', text: failure.message || t('history.could-not-save-the-mistake-details') }
  } finally {
    busy.value = false
  }
}

function openReasons() {
  reasonDialog.value?.showModal()
}

function resetReasonEditor() {
  editingReasonId.value = null
  reasonText.value = ''
  confirmReason.value = null
  reasonError.value = ''
}

function editReason(reason) {
  resetReasonEditor()
  editingReasonId.value = reason.id
  reasonText.value = reason.label
  reasonInput.value?.focus()
}

async function saveReason() {
  if (!reasonText.value || busy.value) return
  busy.value = true
  reasonError.value = ''
  const cmd = { label: reasonText.value }
  if (editingReasonId.value) cmd.id = editingReasonId.value
  try {
    const saved = await command('mistake_book_save_reason', { cmd })
    reasons.value = [...reasons.value.filter(reason => reason.id !== saved.id), saved]
      .sort((a, b) => a.label.localeCompare(b.label, uiLocale.value))
    resetReasonEditor()
  } catch (failure) {
    reasonError.value = failure.message || t('history.could-not-save-the-reason')
  } finally {
    busy.value = false
  }
}

async function deleteReason(id) {
  if (busy.value) return
  busy.value = true
  reasonError.value = ''
  try {
    await command('mistake_book_delete_reason', { cmd: { id } })
    reasons.value = reasons.value.filter(reason => reason.id !== id)
    for (const item of [...occurrences.value, ...drafts.values()]) {
      item.reasonIds = item.reasonIds.filter(key => key !== id)
    }
    if (filters.value.reason === id) await setFilter('reason', '')
    resetReasonEditor()
  } catch (failure) {
    reasonError.value = failure.message || t('history.could-not-delete-the-reason')
  } finally {
    busy.value = false
  }
}

async function prepareMarkdown(snapshot) {
  await fetchDetails(snapshot.map(entry => entry.occurrence))
  if (!active) throw new Error(t('history.mistake-book-closed'))
  return mistakeMarkdown(snapshot.map(entry => ({ ...entry, detail: materials.get(occurrenceKey(entry.occurrence)) })))
}

async function copyEntries(entries) {
  if (copying.value || !entries.length) return
  clearNotice()
  copying.value = true
  const snapshot = entries.map(({ occurrence, count }) => ({ occurrence: { ...occurrence }, count, reason: reasonLabel(occurrence.reasonIds) }))
  const prepared = prepareMarkdown(snapshot)
  // Reserve the clipboard write inside the click gesture while details load.
  const deferredWrite = beginMistakeClipboardWrite(prepared)
  try {
    const markdown = await prepared
    try {
      const copied = await deferredWrite
      if (!active) return
      if (!copied) await navigator.clipboard.writeText(markdown)
      notice.value = { type: 'success', text: props.listeningFills ? t('history.copied-this-fill-in-mistake') : t('history.copied-mistakes', { p0: (snapshot.length) }) }
    } catch {
      copyFallback.value = markdown
      notice.value = { type: 'warning', text: t('history.the-clipboard-is-unavailable-select-and') }
    }
  } catch (failure) {
    if (active) notice.value = { type: 'error', text: failure.message || t('history.could-not-create-mistake-book-markdown') }
  } finally {
    copying.value = false
  }
}

function copyAll() {
  return copyEntries(scope.value.rows.map(row => ({ occurrence: row.current, count: row.attempts.length })))
}

function copySelected() {
  if (selected.value) return copyEntries([{ occurrence: selected.value, count: selectedRow.value.attempts.length }])
}

useDeviceSyncRefresh(() => fetchBook({ silent: true }), {
  busy: () => Boolean(loading.value || busy.value || copying.value || detailOpen.value || reasonText.value
    || editingReasonId.value || confirmReason.value || reasonDialog.value?.open)
})

onMounted(() => {
  void fetchBook()
  if (sentinel.value && typeof IntersectionObserver === 'function') {
    stickyObserver = new IntersectionObserver(([entry]) => { stuck.value = !entry.isIntersecting }, { threshold: 0 })
    stickyObserver.observe(sentinel.value)
  }
})
onBeforeUnmount(() => {
  active = false
  stickyObserver?.disconnect()
  for (const job of detailQueue.splice(0)) job.resolve(unavailable())
})
</script>

<style scoped>
.mistake-book { display: grid; gap: var(--anth-space-4); min-width: 0; }
.mistake-book__sentinel { height: 1px; margin-bottom: -1px; pointer-events: none; }
/* .history-page is the scroll container; sticky pins the bar to its top edge. */
.mistake-book__bar {
  position: sticky;
  top: 0;
  z-index: var(--anth-z-sticky);
  display: grid;
  gap: var(--anth-space-2);
  padding: var(--anth-space-3) 0;
  background: var(--anth-canvas);
  transition: box-shadow var(--anth-duration-fast, 120ms) ease;
}
.mistake-book__bar.is-stuck { box-shadow: 0 6px 10px -8px rgba(34, 32, 28, 0.28); }
.mistake-book__bar-row { display: flex; align-items: flex-end; flex-wrap: wrap; gap: var(--anth-space-2) var(--anth-space-3); min-width: 0; }
.mistake-book__views { flex: none; }
.mistake-book__fields { display: flex; flex: 1 1 360px; flex-wrap: wrap; gap: var(--anth-space-2); min-width: 0; }
.mistake-book__fields .field { flex: 1 1 140px; min-width: 0; }
.mistake-book__fields .input, .mistake-book__fields .select { width: 100%; min-width: 0; }
.mistake-book__bar-row:last-child { align-items: center; }
.mistake-book__count { margin: 0; }
.mistake-book__categories, .mistake-book__actions, .mistake-book__pager { display: flex; align-items: center; flex-wrap: wrap; gap: var(--anth-space-2); }
.mistake-book__categories { flex: 1 1 280px; min-width: 0; }
.mistake-book__bar .mistake-book__actions { margin-inline-start: auto; }
.mistake-book__categories .btn[aria-pressed='true'] { border-color: var(--anth-accent-ink); color: var(--anth-accent-ink); background: var(--anth-accent-soft); }
.mistake-book__notice { min-width: 0; }
.mistake-book__notice textarea { display: block; width: 100%; margin-block: var(--anth-space-2); }
.mistake-book__list, .mistake-book__reason-list { display: grid; gap: var(--anth-space-3); list-style: none; padding: 0; margin: 0; }
.mistake-book__list { grid-template-columns: repeat(2, minmax(0, 1fr)); }
.mistake-book__list > li { display: grid; min-width: 0; }
.mistake-book__row { display: grid; align-content: start; gap: var(--anth-space-1); width: 100%; height: 100%; text-align: left; font: inherit; color: inherit; cursor: pointer; }
.mistake-book__row:hover, .mistake-book__row[aria-pressed='true'] { border-color: var(--anth-accent-ink); }
.mistake-book__row-title { font-weight: var(--anth-weight-semibold); overflow-wrap: anywhere; }
.mistake-book__excerpt { display: -webkit-box; -webkit-box-orient: vertical; -webkit-line-clamp: 2; line-clamp: 2; overflow: hidden; overflow-wrap: anywhere; }
.mistake-book__pager { justify-content: center; }
.mistake-book__modal {
  box-sizing: border-box;
  width: min(880px, calc(100vw - 32px));
  max-width: none;
  max-height: 88dvh;
  padding: 0;
  overflow-y: auto;
  overscroll-behavior: contain;
  border: 1px solid var(--anth-rule);
  border-radius: var(--anth-radius-dialog);
  background: var(--anth-surface-raised);
  color: var(--anth-ink);
  box-shadow: var(--anth-shadow-2);
}
.mistake-book__modal::backdrop { background: var(--anth-scrim); }
.mistake-book__modal .mistake-book__notice { margin: var(--anth-space-4) var(--anth-space-6) 0; }
.mistake-book__modal:not([open]) { display: none; }
.mistake-book__reasons { max-width: min(480px, calc(100vw - 32px)); }
.mistake-book__reasons:not([open]) { display: none; }
.mistake-book__reasons[open] { display: grid; align-content: start; height: fit-content; min-height: 0; gap: var(--anth-space-3); }
.mistake-book__reason-form { display: grid; gap: var(--anth-space-3); min-width: 0; }
.mistake-book__reasons h2 { margin: 0; }
.mistake-book__reason-list, .mistake-book__tags { display: flex; flex-wrap: wrap; gap: 7px; }
.mistake-book__reason-list { max-height: 32vh; overflow-y: auto; padding: 3px; }
.mistake-book__reason-list li, .mistake-book__tags span {
  display: inline-flex; align-items: center; border: 1px solid var(--anth-rule); border-radius: 999px;
  background: var(--anth-accent-soft); max-width: 100%; font-size: 13px;
}
.mistake-book__tags span { padding: 3px 10px; overflow-wrap: anywhere; }
.mistake-book__reason-list button { border: none; background: transparent; color: inherit; cursor: pointer; font: inherit; padding: 6px 4px 6px 11px; overflow-wrap: anywhere; }
.mistake-book__reason-list button:last-child { padding: 4px 10px 4px 5px; font-size: 17px; }
.mistake-book__reason-list button:hover, .mistake-book__reason-list button[aria-pressed=true] { color: var(--anth-accent-ink); text-decoration: underline; }

@media (max-width: 1100px), (max-height: 800px) {
  .mistake-book { gap: var(--anth-space-2); }
  .mistake-book__bar { padding: var(--anth-space-1) 0; }
  /* One row: views, the filter button and the result count. */
  .mistake-book__bar.is-folded { display: flex; flex-wrap: wrap; align-items: center; }
  .is-folded .mistake-book__bar-row { display: contents; }
  .is-folded :is(.mistake-book__fields, .mistake-book__categories, .mistake-book__actions) { display: none; }
  /* The opened panel is taller than one row, so it scrolls with the page. */
  .mistake-book__bar.is-open { position: static; }
  .mistake-book__toggle { min-height: 36px; }
}

@media (max-width: 640px) {
  .mistake-book__list { grid-template-columns: minmax(0, 1fr); }
  .mistake-book__bar .mistake-book__actions { margin-inline-start: 0; }
}

@media (pointer: coarse) {
  .mistake-book__toggle { min-height: 44px; }
}
</style>
