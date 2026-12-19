<template>
  <div class="runified online-suite" data-online-reading-suite>
    <header class="online-suite__header">
      <div>
        <p>{{ t('reading.reading-sets') }}</p>
        <h1>{{ selected?.title || t('reading.build-an-online-set') }}</h1>
      </div>
      <div class="online-suite__actions">
        <button v-if="complete" type="button" :disabled="busy" @click="restart">{{ t('reading.redo-full-set') }}</button>
        <HistoryExitLink :fallback="{ name: 'PracticeLibrary', query: { view: 'browse' } }">{{ complete ? t('reading.back-to-library') : t('reading.save-and-return-to-library') }}</HistoryExitLink>
      </div>
    </header>

    <div class="online-suite__part-bar">
      <nav v-if="suite" :aria-label="t('reading.passages-in-this-set')">
        <button v-for="slot in suite.slots" :key="slot.part" type="button" :disabled="busy"
          :aria-current="selectedPart === slot.part ? 'true' : undefined" :data-online-suite-part="slot.part"
          @click="selectPart(slot.part)">{{ slot.part }} <span>{{ slotLabel(slot) }}</span></button>
      </nav>
      <p v-if="complete" role="status" data-online-suite-score>{{ t('reading.overall-accuracy') }} {{ percentage }}% · {{ suite.correct }}/{{ suite.total }}</p>
      <p v-else-if="message" role="status">{{ message }}</p>
    </div>

    <OnlineSuitePassage v-if="selected?.payload" :key="`${selected.part}:${selected.status}`" :payload="selected.payload"
      :initial-answers="answersFor(selected)" :review="selected.review" :read-only="busy || isLocked(selected)"
      :question-offset="questionOffset" :review-question="reviewQuestion"
      @edit="edit(selected.part, $event)" />
    <section v-else class="online-suite__placeholder" aria-live="polite">
      <p v-if="selected?.error">{{ selected.error }}</p>
      <p v-else-if="selected?.status === 'waiting'">{{ t('reading.waiting-for-the-previous-passage') }}</p>
      <p v-else-if="selected?.status === 'interrupted'">{{ t('providers.jiufen.loading-interrupted') }}</p>
      <p v-else-if="selected">{{ t('reading.loading-this-passage') }}</p>
      <p v-else-if="!error">{{ t('reading.loading-the-set') }}</p>
      <button v-if="stoppedLoad" type="button" :disabled="busy || retryPending" @click="retry">{{ t('reading.retry-loading') }}</button>
    </section>

    <footer class="online-suite__footer">
      <p v-if="error" role="alert" data-online-suite-error>{{ error }}
        <button v-if="reloadError" type="button" :disabled="busy || retryPending" @click="reload()">{{ t('history.retry') }}</button>
      </p>
      <p v-else-if="selected?.status === 'completed'">{{ t('reading.this-passage') }} {{ selected.correct }}/{{ selected.total }} {{ t('reading.correct-2') }}</p>
      <p v-else-if="selected?.error && selected.payload" role="status">{{ selected.error }}</p>
      <span v-else></span>
      <div v-if="suite && !complete" class="online-suite__actions">
        <button v-if="selected?.payload && selected.status !== 'completed'" type="button" :disabled="busy"
          @click="submit(selected.part)">{{ selected.status === 'submitting' ? t('reading.recheck-submission-receipt') : t('reading.submit-this-passage') }}</button>
        <button type="button" :disabled="busy || !canSubmitAll" @click="submit(null)">{{ busy ? t('reading.working') : t('reading.submit-full-set-2') }}</button>
      </div>
    </footer>
  </div>
</template>

<script setup>
import { t } from '../i18n/index.js'
import { computed, onBeforeUnmount, onMounted, ref } from 'vue'
import HistoryExitLink from '@/modules/history/components/HistoryExitLink.vue'
import { useRoute, useRouter } from 'vue-router'
import { onlineReadingSuite as api } from '@/api/online-reading-suite.js'
import OnlineSuitePassage from '@/modules/practice-reading/components/OnlineSuitePassage.vue'
import { suiteDisplayQuestionCount } from '@/modules/practice-reading/suiteNumbering.js'
import { useDraftLeaveGuard } from '@/modules/reading-unified/composables/useDraftLeaveGuard.js'
import '@/modules/reading-unified/styles/unified.css'

const props = defineProps({ suiteId: { type: String, required: true } })
const router = useRouter()
const route = useRoute()
const suite = ref(null)
const requestedPart = typeof route.query.part === 'string' && /^P[1-3]$/.test(route.query.part) ? route.query.part : 'P1'
const selectedPart = ref(requestedPart)
const error = ref('')
const message = ref('')
const busy = ref(false)
const retryPending = ref(false)
const stoppedLoad = computed(() => suite.value?.slots.some(slot => ['failed', 'interrupted'].includes(slot.status)))
const complete = computed(() => suite.value?.status === 'completed')
const selected = computed(() => suite.value?.slots.find(slot => slot.part === selectedPart.value))
const reviewQuestion = computed(() => selectedPart.value === requestedPart && selected.value?.review
  && typeof route.query.question === 'string' ? route.query.question : '')
const canSubmitAll = computed(() => suite.value?.slots.every(slot => slot.payload))
const percentage = computed(() => suite.value?.total > 0 ? Math.round(1000 * suite.value.correct / suite.value.total) / 10 : 0)
const questionOffset = computed(() => {
  const slots = suite.value?.slots || []
  const index = slots.findIndex(slot => slot.part === selectedPart.value)
  return slots.slice(0, Math.max(0, index)).reduce((offset, { payload }) => offset
    + (payload?.questionOrder || []).reduce((sum, id) => sum + suiteDisplayQuestionCount(payload.questionDisplayMap?.[id]), 0), 0)
})
const drafts = new Map()
const savedDrafts = new Map()
let writeChain = Promise.resolve()
let saveTimer
let pollTimer
let disposed = false
let restarting = false
let requestVersion = 0
const reloadError = ref('')
let startClock = null
let restartKey

const isLocked = slot => ['submitting', 'completed'].includes(slot.status)
const editedAnswers = part => drafts.get(part)?.answers ?? savedDrafts.get(part)?.answers
function answersFor(slot) {
  if (isLocked(slot)) return slot.answers || {}
  return editedAnswers(slot.part) ?? slot.answers ?? {}
}

function slotLabel(slot) {
  if (slot.status === 'completed') return t('reading.graded')
  if (slot.status === 'submitting') return t('reading.awaiting-submission-receipt')
  if (slot.payload) return t('reading.ready-to-answer')
  if (slot.status === 'failed') return t('providers.jiufen.passage-load-failed')
  if (slot.status === 'interrupted') return t('providers.jiufen.loading-interrupted')
  return slot.status === 'waiting' ? t('reading.waiting-to-load') : t('reading.loading')
}

function scheduleProgress() {
  clearTimeout(pollTimer)
  if (!disposed && !busy.value && !reloadError.value && suite.value?.slots.some(slot => slot.status === 'loading')) {
    pollTimer = setTimeout(checkProgress, 1200)
  }
}

async function checkProgress() {
  const version = requestVersion
  if (disposed || busy.value) return
  try {
    const progress = await api.progress(props.suiteId)
    if (disposed || version !== requestVersion) return
    const ready = suite.value.slots.filter(slot => slot.payload).length
    if (progress.loading && progress.readyCount === ready) return scheduleProgress()
    await reload()
  } catch (failure) {
    if (!disposed && version === requestVersion) reportReloadError(failure)
  }
}

function reportReloadError(failure) {
  reloadError.value = failure.message || String(failure)
  if (!error.value) error.value = reloadError.value
}

function updateSuite(next) {
  if (!next || disposed) return
  if (reloadError.value && error.value === reloadError.value) error.value = ''
  reloadError.value = ''
  suite.value = next
  if (selected.value?.payload && !isLocked(selected.value) && startClock === null) startClock = performance.now()
  scheduleProgress()
}

async function reload({ resume = false } = {}) {
  clearTimeout(pollTimer)
  const version = ++requestVersion
  try {
    const next = await api.get(props.suiteId)
    if (disposed || version !== requestVersion) return
    updateSuite(next)
    if (resume && next.slots.some(slot => slot.status === 'interrupted')) void retry()
  } catch (failure) {
    if (version !== requestVersion || disposed) return
    reportReloadError(failure)
  }
}

function captureClock(slot) {
  const draft = drafts.get(slot.part) || savedDrafts.get(slot.part)
  const base = draft?.durationMs ?? slot.durationMs ?? 0
  const extra = startClock === null || isLocked(slot) ? 0 : Math.max(0, Math.round(performance.now() - startClock))
  startClock = isLocked(slot) ? null : performance.now()
  return base + extra
}

function rememberDraft(slot, answers = drafts.get(slot.part)?.answers ?? null) {
  drafts.set(slot.part, { answers, durationMs: captureClock(slot) })
}

function edit(part, answers) {
  const slot = selected.value
  if (slot?.part !== part || isLocked(slot)) return
  rememberDraft(slot, answers)
  message.value = t('reading.saving-answers')
  saveTimer ??= setTimeout(() => void flush(), 450)
}

function flush() {
  clearTimeout(saveTimer)
  saveTimer = undefined
  writeChain = writeChain.then(async () => {
    try {
      while (drafts.size) {
        for (const [part, draft] of drafts) {
          await api.save(props.suiteId, part, draft.answers, draft.durationMs)
          savedDrafts.set(part, {
            ...draft,
            answers: draft.answers ?? savedDrafts.get(part)?.answers ?? null
          })
          if (drafts.get(part) === draft) drafts.delete(part)
        }
      }
      message.value = t('reading.answers-saved-on-this-device')
      return true
    } catch (failure) {
      error.value = failure.message
      return false
    }
  })
  return writeChain
}

function captureSelected() {
  if (selected.value?.payload && !isLocked(selected.value) && startClock !== null) {
    rememberDraft(selected.value)
  }
}

async function selectPart(part) {
  if (part === selectedPart.value) return
  captureSelected()
  selectedPart.value = part
  startClock = selected.value?.payload && !isLocked(selected.value) ? performance.now() : null
  await flush()
}

async function retry() {
  if (disposed || retryPending.value || busy.value) return
  retryPending.value = true
  error.value = ''
  clearTimeout(pollTimer)
  const version = ++requestVersion
  try {
    const next = await api.retry(props.suiteId)
    if (version === requestVersion) updateSuite(next)
  } catch (failure) {
    if (!disposed && version === requestVersion) reportReloadError(failure)
  } finally {
    retryPending.value = false
  }
}

async function submit(part) {
  if (busy.value) return
  busy.value = true
  error.value = ''
  clearTimeout(pollTimer)
  ++requestVersion
  try {
    captureSelected()
    if (!await flush()) return
    const slot = suite.value.slots.find(item => item.part === part)
    const next = await api.submit(props.suiteId, part, slot ? answersFor(slot) : null,
      slot ? savedDrafts.get(part)?.durationMs ?? slot.durationMs ?? null : null)
    startClock = null
    updateSuite(next)
  } catch (failure) {
    error.value = failure.message
    await reload()
  } finally {
    busy.value = false
    scheduleProgress()
  }
}

async function restart() {
  if (busy.value) return
  busy.value = true
  error.value = ''
  try {
    restartKey ||= crypto.randomUUID()
    const next = await api.restart(props.suiteId, restartKey)
    restarting = true
    await router.push({ name: 'OnlineReadingSuite', params: { suiteId: next.id } })
  } catch (failure) {
    error.value = failure.message
  } finally {
    restarting = false
    busy.value = false
  }
}

onMounted(() => void reload({ resume: true }))
useDraftLeaveGuard(async (to) => {
  if (restarting && to) return true
  if (busy.value) return false
  captureSelected()
  return flush()
}, (to, from) => to.params.suiteId !== from.params.suiteId)
onBeforeUnmount(() => {
  disposed = true
  clearTimeout(saveTimer)
  clearTimeout(pollTimer)
})
</script>

<style scoped>
.runified.online-suite { grid-template-rows: auto auto minmax(0, 1fr) auto; }
.online-suite__header, .online-suite__part-bar, .online-suite__footer {
  display: flex;
  justify-content: space-between;
  align-items: center;
  flex-wrap: wrap;
  gap: 12px;
  padding: 12px clamp(14px, 3vw, 36px);
  border-bottom: 1px solid var(--line);
  background: var(--panel);
}
.online-suite__header h1 { margin: 3px 0 0; font-size: clamp(19px, 2vw, 26px); }
.online-suite :is(p, nav) { margin: 0; }
.online-suite__header p, .online-suite__part-bar span { color: var(--muted-ink); font-size: 13px; }
.online-suite__actions, .online-suite__part-bar nav { display: flex; flex-wrap: wrap; gap: 8px; }
.online-suite__actions > *, .online-suite__part-bar button, .online-suite__placeholder button {
  display: inline-flex;
  align-items: center;
  gap: 7px;
  min-height: 37px;
  padding: 5px 12px;
  border: 1px solid var(--line);
  border-radius: 6px;
  background: var(--control-bg);
  color: var(--ink);
  text-decoration: none;
}
.online-suite__part-bar button[aria-current='true'] { border-color: var(--focus); background: var(--focus-soft); }
.online-suite__placeholder { align-self: start; display: grid; justify-items: start; gap: 12px; padding: 24px; }
.online-suite__footer { border-bottom: 0; border-top: 1px solid var(--line); }
.online-suite__footer [role='alert'] { color: var(--danger); }
.online-suite__actions button:disabled, .online-suite__part-bar button:disabled { opacity: .5; }

@media (max-width: 760px) {
  .runified.online-suite { height: auto; min-height: 100dvh; grid-template-rows: auto auto 1fr auto; }
}
</style>
