<template>
  <div class="evaluating-page">
    <header class="page-header has-rule">
      <p class="page-header-kicker">{{ t('writing.writing-assessment') }}</p>
      <h1>{{ t('writing.essay-assessment') }}</h1>
      <p class="page-header-desc word-count">{{ t('writing.ielts-writing') }} {{ displayWordCount }} {{ t('writing.words') }}</p>
    </header>

    <div class="evaluating-layout">
      <section class="card evaluating-essay">
        <header class="essay-head">
          <h2>{{ t('writing.essay') }}</h2>
        </header>

        <div class="topic-block">
          <p class="topic-block__label">{{ t('writing.assessment-question') }}</p>
          <p class="topic-block__text">{{ displayTopicText }}</p>
        </div>

        <div class="essay-body">
          <p v-if="!essayContentFull" class="essay-placeholder">{{ t('writing.loading-essay') }}</p>
          <div v-else class="essay-content" lang="en">{{ essayContentFull }}</div>
        </div>
      </section>

      <aside class="status-rail">
        <section class="card rail-progress">
          <h2>{{ isComplete ? t('writing.completed') : error ? t('writing.assessment-incomplete') : t('writing.assessing') }}</h2>
          <div v-if="error" class="evaluation-error" role="alert">
            <p>{{ error.message }}</p>
            <template v-if="suggestsApiKey(error)">
              <span v-if="lanOnly" class="settings-link-hint" style="color: var(--anth-ink-muted)">{{ lanSettingsHint() }}</span>
              <router-link v-else v-slot="{ href }" :to="apiKeySettingsRoute" custom>
                <a class="btn btn-link btn-sm" :href="href" @click.exact.left.prevent="openApiKeySettings">{{ t('writing.configure-an-api-key') }}</a>
              </router-link>
            </template>
            <p class="status-meta">
              {{ simulationBack ? t('writing.your-response-was-saved-with-the-simulation') : t('writing.your-essay-is-saved-locally-retry-or') }}
            </p>
          </div>
          <p v-else class="subtitle">{{ t('writing.assessment-follows-the-ielts-writing-criteria') }}</p>
          <div class="progress-header" :data-evaluation-stage="terminalStatus || currentStage">
            <p id="assessment-stage-label" class="stage-label" :class="{ 'stage-label--failed': error && !isComplete }">{{ currentStageLabel }}</p>
            <span v-if="progress !== null" class="progress-figure" aria-hidden="true">{{ formatUiNumber(progress / 100, { style: 'percent' }) }}</span>
          </div>
          <div
            class="progress-bar"
            :class="{ 'progress-bar--receiving': activity === 'receiving' }"
            role="progressbar"
            :aria-label="t('writing.assessment-progress-label')"
            :aria-valuenow="progress"
            aria-describedby="assessment-stage-label assessment-progress-status"
          >
            <div class="progress-bar-fill" :style="{ width: `${progress ?? 0}%` }"></div>
            <div v-if="isActive" class="progress-bar-activity" :style="{ left: `${progress ?? 0}%` }"></div>
          </div>
          <div
            id="assessment-progress-status"
            class="progress-status"
            role="status"
            :data-evaluation-activity="isActive ? activity : null"
          >
            <p v-if="reviewProgressText">{{ reviewProgressText }}</p>
            <p v-if="activityText">
              {{ activityText }}
              <span v-if="activity === 'receiving' && received" class="received-count" aria-hidden="true">{{ t('writing.assessment-chunks-received', { count: formatUiNumber(received) }) }}</span>
            </p>
          </div>

          <div class="rail-actions">
            <button v-if="isComplete" class="btn btn-primary" :disabled="isCancelling || isOpeningResult" @click="navigateToResult">
              {{ t('writing.view-results') }}
            </button>
            <button v-else :class="['btn', error ? 'btn-primary' : 'btn-ghost']" :disabled="isRetrying || isCancelling" @click="handleRetry">
              {{ isRetrying ? t('writing.retrying') : t('writing.retry-assessment') }}
            </button>
            <router-link v-if="simulationBack" class="btn btn-secondary" :to="simulationBack">{{ t('writing.return-to-simulation') }}</router-link>
            <button v-else-if="!isComplete" class="btn btn-secondary" :disabled="isRetrying || isCancelling" @click="handleCancel">
              {{ isCancelling ? t('writing.returning-to-writing') : error ? t('writing.back-to-editing') : t('writing.cancel-assessment') }}
            </button>
          </div>
        </section>

        <section class="card rail-section rail-log">
          <h3>{{ t('writing.progress-log') }}</h3>
          <div v-if="recentLogs.length > 0" class="log-list scroll-region" role="log" aria-live="polite" aria-relevant="additions text" :aria-label="t('writing.assessment-progress-log')">
            <div v-for="item in recentLogs" :key="item.id" class="log-item">
              <span class="log-time">{{ item.time }}</span>
              <span class="log-message">{{ item.message }}</span>
            </div>
          </div>
          <div v-else class="log-list" role="status" aria-live="polite">
            <p class="rail-empty">{{ t('writing.preparing-assessment') }}</p>
          </div>
        </section>
      </aside>
    </div>
  </div>
</template>

<script setup>
import { formatUiDate, formatUiNumber, t } from '../i18n/index.js'
import { computed, ref, onMounted, onUnmounted } from 'vue'
import { isNavigationFailure, NavigationFailureType, useRouter, useRoute } from 'vue-router'
import { evaluate, getErrorMessage, resolveApiErrorMessage } from '@/api/client.js'
import { getDraft } from '@/api/writing-repository.js'
import { returnToWritingSimulation } from '@/modules/writing/writingSimulationRoutes.js'
import { apiKeySettingsRoute, suggestsApiKey } from '@/utils/api-key-recovery.js'
import { lanBlocksRoute, lanSettingsHint } from '@/utils/lan-mode.js'

const lanOnly = lanBlocksRoute('Settings')

const props = defineProps({
  sessionId: {
    type: String,
    required: true
  }
})

const router = useRouter()
const route = useRoute()
const simulationBack = computed(() => returnToWritingSimulation(route.query))
let isMounted = false
let apiKeyNavigationPending = false
let resultTimer
let loadRevision = 0
let lastSequence = 0
let pendingEvents = []
let hasEvaluationIdentity = false

const error = ref(null)
const currentStage = ref('preparing')
const terminalStatus = ref(null)
const workProgress = ref(null)
const reviewProgress = ref(null)
const activity = ref('working')
const received = ref(0)
const isOpeningResult = ref(false)
const timelineLogs = ref([])
const isRetrying = ref(false)
const isCancelling = ref(false)
const currentEvaluationId = ref(null)
let eventListenerId = null
let lastLogSignature = ''

const STAGE_LABELS = {
  preparing: 'writing.preparing',
  scoring: 'writing.scoring',
  reviewing: 'writing.preparing-detailed-feedback',
  finalizing: 'writing.saving-assessment'
}
const STAGES = Object.keys(STAGE_LABELS)
const PROGRESS_TRANSITION_MS = 220

onMounted(() => {
  isMounted = true
  eventListenerId = evaluate.onEvent(handleEvent)
  if (route.query.startError) {
    error.value = { code: String(route.query.startError), message: getErrorMessage(String(route.query.startError)) }
    appendLog('error', error.value.message)
  }
  void hydrateSessionState()
})

onUnmounted(() => {
  isMounted = false
  clearTimeout(resultTimer)
  pendingEvents = []
  evaluate.removeEventListener(eventListenerId)
  eventListenerId = null
})

const recentLogs = computed(() => timelineLogs.value.slice(-3))
const isComplete = computed(() => terminalStatus.value === 'completed')
const isActive = computed(() => !terminalStatus.value && !error.value)
const progress = computed(() => {
  if (isComplete.value) return 100
  if (!workProgress.value) return null
  const { completed, total } = workProgress.value
  return Math.min(99, Math.floor(100 * completed / total))
})
const currentStageLabel = computed(() => {
  if (isComplete.value) return t('writing.completed')
  if (terminalStatus.value === 'cancelled') return t('writing.assessment-cancelled')
  if (terminalStatus.value === 'interrupted') return t('writing.assessment-interrupted')
  if (error.value) return t('writing.assessment-failed')
  return t(STAGE_LABELS[currentStage.value])
})
const reviewProgressText = computed(() => {
  if (currentStage.value !== 'reviewing' || !reviewProgress.value || isComplete.value) return ''
  const { completed, total } = reviewProgress.value
  return t('writing.review-batch-progress', { completed: formatUiNumber(completed), total: formatUiNumber(total) })
})
const activityText = computed(() => {
  if (!isActive.value) return ''
  if (activity.value === 'waiting') return t('writing.waiting-for-assessment-output')
  if (activity.value === 'receiving') return t('writing.receiving-assessment-output')
  return ''
})

const tempDraft = ref(null)

const essayContentFull = computed(() => {
  return tempDraft.value?.content || ''
})

const displayTopicText = computed(() => {
  return tempDraft.value?.topic_text || t('writing.loading-the-question')
})

const displayWordCount = computed(() => {
  return tempDraft.value?.word_count || 0
})
function handleEvent(event) {
  if (!isCurrentSession(event?.sessionId) || !event.evaluationId) return
  if (!hasEvaluationIdentity) {
    pendingEvents.push(event)
    return
  }
  if (event.evaluationId !== currentEvaluationId.value || terminalStatus.value) return
  const hasSequence = Number.isSafeInteger(event.sequence) && event.sequence > 0
  if (event.type === 'progress' && !hasSequence) return
  if (hasSequence) {
    if (event.sequence <= lastSequence) return
    lastSequence = event.sequence
  }
  const data = event.data || {}

  switch (event.type) {
    case 'stage':
      applyStage(data.stage || data.name, event)
      break

    case 'progress':
      applyProgress(data, event)
      break

    case 'score':
      appendLog('score', t('writing.scores-are-ready'), event)
      break

    case 'review':
      if (data.overall || data.annotations?.length) appendLog('review', t('writing.paragraph-feedback-is-ready'), event)
      break

    case 'complete': {
      terminalStatus.value = 'completed'
      if (!apiKeyNavigationPending) error.value = null
      appendLog('complete', t('writing.assessment-complete'), event)
      const reducedMotion = window.matchMedia?.('(prefers-reduced-motion: reduce)').matches
      resultTimer = setTimeout(navigateToResult, reducedMotion ? 0 : PROGRESS_TRANSITION_MS)
      break
    }

    case 'error':
      terminalStatus.value = 'failed'
      error.value = {
        code: data.code,
        message: data.message || resolveApiErrorMessage(data),
        context: data.context
      }
      appendLog('error', error.value.message, event)
      break

    case 'cancelled':
    case 'interrupted':
      terminalStatus.value = event.type
      error.value = {
        code: event.type,
        message: t(event.type === 'cancelled'
          ? 'writing.assessment-cancelled-the-essay-draft-is-saved'
          : 'writing.assessment-interrupted')
      }
      appendLog(event.type, error.value.message, event)
      break

    case 'log':
      appendLog('log', data.message || t('writing.assessment-log-updated'), event)
      break
  }
}

function installEvaluation(evaluationId, events = [], evaluation = null) {
  currentEvaluationId.value = evaluationId
  hasEvaluationIdentity = true
  const orderedEvents = [...events, ...pendingEvents].sort(
    (a, b) => (a.sequence || Number.MAX_SAFE_INTEGER) - (b.sequence || Number.MAX_SAFE_INTEGER)
  )
  pendingEvents = []
  for (const event of orderedEvents) handleEvent(event)
  applyStage(evaluation?.stage)
}

function isCurrentSession(sessionId) {
  return isMounted && route.name === 'Evaluating' && !!sessionId
    && sessionId === props.sessionId && sessionId === route.params.sessionId
}

async function hydrateSessionState() {
  const sessionId = props.sessionId
  const revision = ++loadRevision
  try {
    const { draft } = await getDraft(sessionId)
    if (!isCurrentSession(sessionId) || revision !== loadRevision) return
    if (draft) {
      tempDraft.value = {
        task_type: draft.taskType || draft.task_type || '',
        mode: draft.mode || '',
        topic_id: String(draft.assetId ?? draft.asset_id ?? '').trim(),
        topic_text: draft.promptSnapshot || draft.prompt_snapshot || '',
        content: draft.contentText || draft.content_text || '',
        word_count: draft.wordCount ?? draft.word_count ?? 0
      }
    }
    const state = await evaluate.getSessionState(sessionId)
    if (!isCurrentSession(sessionId) || revision !== loadRevision) return
    if (tempDraft.value && !tempDraft.value.task_type) {
      tempDraft.value.task_type = state.evaluation?.taskType || ''
    }
    installEvaluation(state.evaluationId, state.events, state.evaluation)
  } catch (sessionError) {
    if (!isCurrentSession(sessionId) || revision !== loadRevision) return
    console.warn(t('writing.could-not-read-assessment-status'), sessionError)
    if (!error.value) {
      error.value = { code: sessionError?.code, message: t('writing.assessment-status-unavailable') }
      appendLog('error', error.value.message)
    }
  }
}

async function handleCancel() {
  if (isRetrying.value || isCancelling.value || isComplete.value) return
  const sessionId = props.sessionId
  isCancelling.value = true
  try {
    if (currentEvaluationId.value) {
      try {
        const cancelled = await evaluate.cancel(sessionId)
        if (cancelled.cancelled) {
          handleEvent({ type: 'cancelled', sessionId, evaluationId: cancelled.evaluationId })
        } else {
          appendLog('system', t('writing.the-original-assessment-ended-or-could-not'))
        }
      } catch (cancelError) {
        // Editing must not depend on best-effort cancellation. The clone command
        // snapshots immutable input, so a provider that finishes late can only
        // affect the original historical attempt.
        console.warn(t('writing.cancellation-failed-creating-an-editable-copy'), cancelError)
        appendLog('system', t('writing.cancellation-could-not-be-confirmed-an-independent'))
      }
    }
    if (!isCurrentSession(sessionId)) return
    const draft = await evaluate.cloneDraft(sessionId)
    if (!isCurrentSession(sessionId)) return
    const attemptId = draft.attemptId || draft.attempt_id
    const failure = await router.push({
      name: 'Compose',
      query: { resumeAttemptId: attemptId }
    })
    if (isNavigationFailure(failure, NavigationFailureType.aborted) && isCurrentSession(sessionId)) {
      appendLog('system', t('writing.return-to-writing-was-blocked'))
    }
  } catch (err) {
    if (!isCurrentSession(sessionId)) return
    console.error(t('writing.could-not-cancel-and-create-an-editable'), err)
    const message = resolveApiErrorMessage(err, String(err?.code || 'cancel_failed'))
    if (!isComplete.value) error.value = { code: 'cancel_failed', message }
    appendLog('error', t('writing.cancellation-failed', { p0: (message) }))
  } finally {
    isCancelling.value = false
    if (isComplete.value && isCurrentSession(sessionId)) void navigateToResult()
  }
}

function retryTaskType() {
  const value = String(tempDraft.value?.task_type || '').trim()
  return value === 'task1' || value === 'task2' ? value : null
}

async function handleRetry() {
  if (isRetrying.value || isCancelling.value || isComplete.value) return

  error.value = null
  const taskType = retryTaskType()
  if (!taskType) {
    error.value = {
      code: 'start_failed',
      message: t('writing.the-writing-task-type-is-unavailable-return')
    }
    appendLog('error', error.value.message)
    return
  }

  isRetrying.value = true
  const sessionId = props.sessionId
  const previousEvaluationId = currentEvaluationId.value
  loadRevision += 1
  hasEvaluationIdentity = false
  pendingEvents = []
  lastSequence = 0
  terminalStatus.value = null
  currentStage.value = 'preparing'
  activity.value = 'working'
  received.value = 0
  workProgress.value = null
  reviewProgress.value = null
  timelineLogs.value = []
  lastLogSignature = ''
  appendLog('system', t('writing.restarting-assessment'))

  try {
    try {
      await evaluate.cancel(sessionId)
    } catch (cancelError) {
      console.warn(t('writing.could-not-cancel-the-previous-assessment-opening'), cancelError)
    }
    if (!isCurrentSession(sessionId)) return

    const result = await evaluate.retry({
      sessionId,
      task_type: taskType,
      retryOf: previousEvaluationId
    })
    if (!isCurrentSession(sessionId)) return
    appendLog('system', t('writing.a-new-assessment-is-starting'))
    installEvaluation(result.evaluationId)
  } catch (retryError) {
    if (!isCurrentSession(sessionId)) return
    console.error(t('writing.retry-failed'), retryError)
    const code = String(retryError?.code || 'unknown_error')
    const message = resolveApiErrorMessage(retryError, code)
    error.value = { code, message, context: retryError?.context }
    hasEvaluationIdentity = true
    pendingEvents = []
    appendLog('error', t('writing.retry-failed-2', { p0: (message) }))
  } finally {
    isRetrying.value = false
  }
}

async function openApiKeySettings() {
  if (apiKeyNavigationPending) return
  apiKeyNavigationPending = true

  try {
    const failure = await router.push(apiKeySettingsRoute)
    if (!isNavigationFailure(failure, NavigationFailureType.aborted)) return
  } catch (err) {
    console.error(t('writing.could-not-open-api-key-settings'), err)
  } finally {
    apiKeyNavigationPending = false
  }

  if (isComplete.value) void navigateToResult()
}

async function navigateToResult() {
  const sessionId = props.sessionId
  if (!isComplete.value || apiKeyNavigationPending || isCancelling.value || isOpeningResult.value || !isCurrentSession(sessionId)) return
  clearTimeout(resultTimer)
  isOpeningResult.value = true

  try {
    const failure = await router.replace({
      name: 'Result',
      params: { sessionId },
      query: simulationBack.value ? { writingSimulation: simulationBack.value.params.simulationId } : {}
    })
    if (isNavigationFailure(failure, NavigationFailureType.aborted) && isCurrentSession(sessionId)) {
      appendLog('system', t('writing.result-navigation-was-blocked'))
    }
  } catch (err) {
    console.error(t('writing.could-not-open-the-results'), err)
  } finally {
    isOpeningResult.value = false
  }
}

function applyStage(value, event = null) {
  const stage = String(value || '').toLowerCase()
  if (terminalStatus.value || STAGES.indexOf(stage) < STAGES.indexOf(currentStage.value)) return false
  const changed = stage !== currentStage.value
  if (changed) {
    currentStage.value = stage
    activity.value = 'working'
    received.value = 0
  }
  if (event && (changed || (stage === 'preparing' && !timelineLogs.value.some(item => item.kind === 'stage')))) {
    appendLog('stage', t(STAGE_LABELS[stage]), event)
  }
  return true
}

function applyProgress(data, event) {
  if (!applyStage(data.stage, event)) return

  const { completed, total, reviewCompleted, reviewTotal } = data
  if (isWorkCount(completed, total) && completed < total) {
    const previous = workProgress.value
    if (!previous || (previous.total === total && completed >= previous.completed)) {
      workProgress.value = { completed, total }
    }
  }
  if (isWorkCount(reviewCompleted, reviewTotal)) {
    const previous = reviewProgress.value
    if (!previous || (previous.total === reviewTotal && reviewCompleted >= previous.completed)) {
      reviewProgress.value = { completed: reviewCompleted, total: reviewTotal }
    }
  }
  if (['waiting', 'receiving', 'working'].includes(data.activity)) {
    activity.value = data.activity
    received.value = Number.isSafeInteger(data.received) && data.received > 0 ? data.received : 0
  }
}

function isWorkCount(completed, total) {
  return Number.isSafeInteger(completed) && Number.isSafeInteger(total) && total > 0 && completed >= 0 && completed <= total
}

function appendLog(kind, message, event = null) {
  const text = String(message || '').trim()
  if (!text) return

  const signature = [
    kind,
    typeof event?.sequence === 'number' ? event.sequence : '',
    text
  ].join(':')
  if (signature === lastLogSignature) {
    return
  }
  lastLogSignature = signature

  const time = formatUiDate(event?.createdAt || Date.now(), { hour: '2-digit', minute: '2-digit', second: '2-digit', hour12: false })
  timelineLogs.value = [
    ...timelineLogs.value,
    {
      id: signature,
      kind,
      time,
      message: text
    }
  ].slice(-30)
}

</script>
<style scoped>
/* Evaluating: the essay as a card of prose, progress as a card in the rail. */
.evaluating-layout {
  display: grid;
  grid-template-columns: minmax(0, 1.5fr) minmax(260px, 0.8fr);
  align-items: start;
  gap: var(--anth-space-6);
}

.evaluating-essay {
  min-width: 0;
}

.essay-head {
  padding-bottom: var(--anth-space-3);
  border-bottom: 1px solid var(--anth-rule);
}

.essay-head h2 {
  margin: 0;
}

.topic-block {
  margin: 20px 0 28px;
}

.topic-block__label {
  margin: 0 0 4px;
  color: var(--anth-ink-muted);
  font-family: var(--anth-font-sans);
  font-size: var(--anth-text-sm);
  font-weight: var(--anth-weight-normal);
}

.topic-block__text {
  max-width: var(--anth-measure);
  margin: 0;
  color: var(--anth-ink-soft);
  font-family: var(--anth-font-serif);
  font-style: italic;
  line-height: var(--anth-leading-relaxed);
}

.essay-body {
  min-height: 320px;
}

.essay-content {
  max-width: var(--anth-measure);
  color: var(--anth-ink);
  font-family: var(--anth-font-serif);
  font-size: 1.0625rem;
  line-height: 1.85;
  white-space: pre-wrap;
}

.essay-placeholder {
  margin: 0;
  color: var(--anth-ink-faint);
}

.status-rail {
  position: sticky;
  top: calc(var(--anth-nav-height) + 24px);
  display: grid;
  gap: 28px;
  min-width: 0;
}

.rail-progress h2 {
  margin: 0;
}

.subtitle {
  margin: 4px 0 0;
  color: var(--anth-ink-soft);
  font-size: var(--anth-text-sm);
}

.evaluation-error {
  display: grid;
  gap: 4px;
  margin-top: 8px;
  padding-left: 12px;
  border-left: 2px solid var(--anth-danger);
}

.evaluation-error p {
  margin: 0;
  color: var(--anth-danger);
  font-size: var(--anth-text-sm);
}

.evaluation-error .status-meta {
  color: var(--anth-ink-soft);
  font-size: var(--anth-text-xs);
}

.progress-header {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
  margin: 20px 0 10px;
}

.progress-figure {
  color: var(--anth-ink-strong);
  font-size: var(--anth-text-sm);
  font-variant-numeric: lining-nums tabular-nums;
}

.progress-bar {
  position: relative;
  overflow: hidden;
  height: 4px;
  border-radius: 2px;
  background: var(--anth-rule);
}

.progress-bar-fill {
  height: 100%;
  background: var(--anth-ink);
  transition: width 220ms ease-out;
}

.progress-bar-activity {
  position: absolute;
  inset-block: 0;
  right: 0;
  overflow: hidden;
  transition: left 220ms ease-out;
}

.progress-bar-activity::after {
  content: "";
  display: block;
  width: 45%;
  height: 100%;
  background: linear-gradient(90deg, transparent, var(--anth-ink-muted), transparent);
  opacity: 0.45;
  animation: evaluation-activity 1.8s linear infinite;
}

.progress-bar--receiving .progress-bar-activity::after {
  opacity: 0.8;
  animation-duration: 1.25s;
}

@keyframes evaluation-activity {
  from { transform: translateX(-100%); }
  to { transform: translateX(222.3%); }
}

.progress-status:not(:empty) {
  display: grid;
  gap: 4px;
  margin-top: 8px;
  color: var(--anth-ink-soft);
  font-size: var(--anth-text-xs);
}

.progress-status p {
  margin: 0;
}

.received-count {
  display: inline-block;
  margin-inline-start: 6px;
  color: var(--anth-ink-muted);
  font-variant-numeric: tabular-nums;
}

.stage-label {
  display: flex;
  align-items: center;
  gap: 8px;
  margin: 0;
  color: var(--anth-ink-soft);
  font-size: var(--anth-text-sm);
}

.stage-label::before {
  content: "";
  width: 7px;
  height: 7px;
  background: var(--anth-ink);
}

.stage-label--failed {
  color: var(--anth-danger);
}

.stage-label--failed::before {
  background: var(--anth-danger);
}

.rail-section h3 {
  margin: 0 0 8px;
  font-family: var(--anth-font-sans);
  font-size: var(--anth-text-sm);
  font-weight: var(--anth-weight-semibold);
}

.log-list {
  display: grid;
  max-height: 300px;
  border-top: 1px solid var(--anth-rule);
}

.log-item {
  display: grid;
  grid-template-columns: auto minmax(0, 1fr);
  gap: 12px;
  padding: 7px 0;
  border-bottom: 1px solid var(--anth-border-subtle);
  font-size: var(--anth-text-xs);
  animation: atlas-fade-in var(--anth-duration-normal) var(--anth-ease) both;
}

.log-time {
  color: var(--anth-ink-muted);
  font-variant-numeric: lining-nums tabular-nums;
}

.log-message {
  color: var(--anth-ink-soft);
}

.rail-empty {
  margin: 0;
  padding: 10px 0;
  color: var(--anth-ink-muted);
  font-size: var(--anth-text-sm);
}

.rail-actions {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: var(--anth-space-3);
  margin-top: var(--anth-space-5);
  padding-top: var(--anth-space-4);
  border-top: 1px solid var(--anth-rule);
}

@media (prefers-reduced-motion: reduce) {
  .progress-bar-fill,
  .progress-bar-activity {
    transition: none;
  }

  .progress-bar-activity::after {
    width: 100%;
    animation: none;
  }
}

@media (max-width: 960px) {
  .evaluating-layout {
    grid-template-columns: 1fr;
    gap: var(--anth-space-5);
  }

  .status-rail {
    position: static;
    order: -1;
  }

  .essay-body {
    min-height: 0;
  }
}
</style>
