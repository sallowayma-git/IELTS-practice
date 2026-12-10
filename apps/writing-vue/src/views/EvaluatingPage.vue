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
          <div v-else class="typewriter-content">
            {{ displayedEssayContent }}<span class="cursor-blink" v-if="progress < 100"></span>
          </div>
        </div>
      </section>

      <aside class="status-rail">
        <section class="card rail-progress">
          <h2>{{ error ? t('writing.assessment-incomplete') : t('writing.assessing') }}</h2>
          <div v-if="error" class="evaluation-error" role="alert">
            <p>{{ error.message }}</p>
            <router-link v-if="suggestsApiKey(error)" v-slot="{ href }" :to="apiKeySettingsRoute" custom>
              <a class="btn btn-link btn-sm" :href="href" @click.exact.left.prevent="openApiKeySettings">{{ t('writing.configure-an-api-key') }}</a>
            </router-link>
            <p class="status-meta">
              {{ simulationBack ? t('writing.your-response-was-saved-with-the-simulation') : t('writing.your-essay-is-saved-locally-retry-or') }}
            </p>
          </div>
          <p v-else class="subtitle">{{ t('writing.assessment-follows-the-ielts-writing-criteria') }}</p>
          <p class="progress-figure"><span>{{ progress }}</span>%</p>
          <div class="progress-rail" role="progressbar" :aria-valuenow="progress" aria-valuemin="0" aria-valuemax="100" :aria-label="t('writing.assessment-progress', { p0: (progress) })">
            <div class="progress-bar">
              <div class="progress-bar-fill" :style="{ width: `${progress}%` }"></div>
            </div>
          </div>
          <p class="stage-label" :class="{ 'stage-label--failed': error }">{{ currentStageLabel }}</p>

          <div class="rail-actions">
            <button :class="['btn', error ? 'btn-primary' : 'btn-ghost']" :disabled="isRetrying || isComplete" @click="handleRetry">
              {{ isRetrying ? t('writing.retrying') : t('writing.retry-assessment') }}
            </button>
            <router-link v-if="simulationBack" class="btn btn-secondary" :to="simulationBack">{{ t('writing.return-to-simulation') }}</router-link>
            <button v-else class="btn btn-secondary" :disabled="isRetrying || isCancelling" @click="handleCancel">
              {{ isCancelling ? t('writing.returning-to-writing') : t('writing.cancel-assessment') }}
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
import { t } from '../i18n/index.js'
import { computed, ref, watch, onMounted, onUnmounted } from 'vue'
import { isNavigationFailure, NavigationFailureType, useRouter, useRoute } from 'vue-router'
import { evaluate, getErrorMessage, resolveApiErrorMessage } from '@/api/client.js'
import { getDraft } from '@/api/writing-repository.js'
import { returnToWritingSimulation } from '@/modules/writing/writingSimulationRoutes.js'
import { normalizeMap } from '@/utils/evaluation-result.js'
import { apiKeySettingsRoute, suggestsApiKey } from '@/utils/api-key-recovery.js'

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

const progress = ref(0)
const statusMessage = ref(t('writing.preparing-assessment-2'))
const sentences = ref([])
const feedback = ref('')
const error = ref(null)
const currentStage = ref('preparing')
const stageMessage = ref(t('writing.preparing-assessment-2'))
const isComplete = ref(false)
const hasNavigatedToResult = ref(false)
const timelineLogs = ref([])
const isRetrying = ref(false)
const isCancelling = ref(false)
const currentEvaluationId = ref(null)
let eventListenerId = null
const seenEventSequences = new Set()
let lastLogSignature = ''

const fullResult = ref({
  id: '',
  status: 'queued',
  stage: 'preparing',
  score: null,
  feedback: null
})

onMounted(() => {
  isMounted = true
  eventListenerId = evaluate.onEvent(handleEvent)
  if (route.query.startError) {
    error.value = { code: String(route.query.startError), message: getErrorMessage(String(route.query.startError)) }
    currentStage.value = 'failed'
    stageMessage.value = error.value.message
    appendLog('error', error.value.message)
  }
  void hydrateSessionState()
})

onUnmounted(() => {
  isMounted = false
  evaluate.removeEventListener(eventListenerId)
  eventListenerId = null
})

const recentLogs = computed(() => timelineLogs.value.slice(-3))

const currentStageLabel = computed(() => stageLabel(currentStage.value, stageMessage.value))

const tempDraft = ref(null)

const essayContentFull = computed(() => {
  return tempDraft.value?.content || ''
})

const displayedEssayContent = ref('')
const currentDisplayLength = ref(0)
let typewriterTimeout = null
const TYPEWRITER_INTERVAL_MS = 15

function prefersReducedMotion() {
  return typeof window !== 'undefined'
    && window.matchMedia?.('(prefers-reduced-motion: reduce)').matches
}

function startTypewriter(newProgress) {
  if (typewriterTimeout) clearTimeout(typewriterTimeout)
  
  const text = essayContentFull.value
  if (!text) return
  
  const targetRatio = Math.max(0, Math.min(100, newProgress)) / 100
  const targetLen = Math.floor(text.length * targetRatio)

  if (prefersReducedMotion()) {
    currentDisplayLength.value = targetLen
    displayedEssayContent.value = text.substring(0, targetLen)
    return
  }
  
  if (currentDisplayLength.value >= targetLen && newProgress < 100) return
  
  const tick = () => {
    if (currentDisplayLength.value < targetLen) {
      const gap = targetLen - currentDisplayLength.value
      let step = gap > 80 ? Math.floor(gap / 25) + 1 : 1
      
      currentDisplayLength.value += step
      if (currentDisplayLength.value > targetLen) {
        currentDisplayLength.value = targetLen
      }
      displayedEssayContent.value = text.substring(0, currentDisplayLength.value)
      
      if (currentDisplayLength.value < text.length) {
        typewriterTimeout = setTimeout(tick, TYPEWRITER_INTERVAL_MS)
      }
    }
  }
  tick()
}

watch(progress, (newVal) => {
  startTypewriter(newVal)
})

const displayTopicText = computed(() => {
  return tempDraft.value?.topic_text || t('writing.loading-the-question')
})

const displayWordCount = computed(() => {
  return tempDraft.value?.word_count || 0
})




function handleEvent(event) {
  if (!event || typeof event !== 'object') return
  if (!isCurrentSession(event.sessionId)) return
  if (
    currentEvaluationId.value
    && event.evaluationId
    && event.evaluationId !== currentEvaluationId.value
  ) return
  if (typeof event.sequence === 'number') {
    if (seenEventSequences.has(event.sequence)) {
      return
    }
    seenEventSequences.add(event.sequence)
  }

  switch (event.type) {
    case 'stage':
      appendLog('stage', stageLabel(event.data?.stage), event)
      applyStageFromPayload(event.data)
      break

    case 'score':
      appendLog('score', t('writing.scores-are-ready'), event)
      applyStage('scoring', t('writing.scores-are-ready-preparing-detailed-feedback'))
      fullResult.value.score = event.data
      break

    case 'review':
      appendLog('review', t('writing.paragraph-feedback-is-ready'), event)
      applyStage('reviewing', t('writing.preparing-feedback-for-paragraphs-and-sentences'))
      feedback.value = event.data?.overall || ''
      sentences.value = Array.isArray(event.data?.sentences) ? event.data.sentences : []
      fullResult.value.feedback = event.data
      break

    case 'complete':
      appendLog('complete', t('writing.assessment-complete-opening-the-results'), event)
      isComplete.value = true
      applyStage('completed', t('writing.assessment-complete'))
      progress.value = 100
      statusMessage.value = t('writing.assessment-complete')
      if (event.data?.evaluation && typeof event.data.evaluation === 'object') {
        fullResult.value = { ...fullResult.value, ...event.data.evaluation }
      }
      void navigateToResult()
      break

    case 'error':
      appendLog('error', event.data?.message || getErrorMessage(event.data?.code), event)
      error.value = {
        code: event.data.code,
        message: event.data.message || getErrorMessage(event.data.code),
        context: event.data.context
      }
      currentStage.value = 'failed'
      stageMessage.value = error.value.message
      statusMessage.value = error.value.message
      break

    case 'cancelled':
      appendLog('cancelled', t('writing.assessment-cancelled-the-essay-draft-is-saved'), event)
      error.value = null
      break

    case 'log':
      appendLog('log', event.data?.message || t('writing.assessment-log-updated'), event)
      break
  }
}

function isCurrentSession(sessionId) {
  return isMounted && route.name === 'Evaluating' && !!sessionId
    && sessionId === props.sessionId && sessionId === route.params.sessionId
}

async function hydrateSessionState() {
  const sessionId = props.sessionId
  try {
    const { draft } = await getDraft(sessionId)
    if (!isCurrentSession(sessionId)) return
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
    if (!isCurrentSession(sessionId)) return
    currentEvaluationId.value = state.evaluationId
    if (tempDraft.value && !tempDraft.value.task_type) {
      tempDraft.value.task_type = state.evaluation?.taskType || ''
    }
    const events = Array.isArray(state?.events) ? state.events : []
    for (const event of events) {
      handleEvent(event)
    }
  } catch (sessionError) {
    console.warn(t('writing.could-not-read-assessment-status'), sessionError)
  }
}

async function handleCancel() {
  if (isRetrying.value || isCancelling.value) return
  isCancelling.value = true
  try {
    if (currentEvaluationId.value) {
      try {
        const cancelled = await evaluate.cancel(props.sessionId)
        if (!cancelled?.cancelled) {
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
    const draft = await evaluate.cloneDraft(props.sessionId)
    const attemptId = draft.attemptId || draft.attempt_id
    await router.push({
      name: 'Compose',
      query: { resumeAttemptId: attemptId }
    })
  } catch (err) {
    console.error(t('writing.could-not-cancel-and-create-an-editable'), err)
    const message = resolveApiErrorMessage(err, String(err?.code || 'cancel_failed'))
    error.value = { code: 'cancel_failed', message }
    appendLog('error', t('writing.cancellation-failed', { p0: (message) }))
  } finally {
    isCancelling.value = false
  }
}

function retryTaskType() {
  const value = String(tempDraft.value?.task_type || '').trim()
  return value === 'task1' || value === 'task2' ? value : null
}

async function handleRetry() {
  if (isRetrying.value || isComplete.value) return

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
  appendLog('system', t('writing.restarting-assessment'))

  try {
    try {
      await evaluate.cancel(props.sessionId)
    } catch (cancelError) {
      console.warn(t('writing.could-not-cancel-the-previous-assessment-opening'), cancelError)
    }

    const result = await evaluate.retry({
      sessionId: props.sessionId,
      task_type: taskType,
      retryOf: currentEvaluationId.value
    })

    currentEvaluationId.value = result.evaluationId
    seenEventSequences.clear()
    isComplete.value = false
    progress.value = 0
    applyStage('preparing', t('writing.preparing-assessment-2'))
    appendLog('system', t('writing.a-new-assessment-is-starting'))
  } catch (retryError) {
    console.error(t('writing.retry-failed'), retryError)
    const code = String(retryError?.code || 'unknown_error')
    const message = resolveApiErrorMessage(retryError, code)
    error.value = { code, message, context: retryError?.context }
    appendLog('error', t('writing.retry-failed-2', { p0: (message) }))
  } finally {
    isRetrying.value = false
  }
}

async function handleBack() {
  if (!isComplete.value) await handleCancel()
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
  if (apiKeyNavigationPending || hasNavigatedToResult.value || !isCurrentSession(props.sessionId)) return
  hasNavigatedToResult.value = true

  try {
    await router.replace({
      name: 'Result',
      params: { sessionId: props.sessionId },
      query: simulationBack.value ? { writingSimulation: simulationBack.value.params.simulationId } : {}
    })
  } catch (err) {
    hasNavigatedToResult.value = false
    console.error(t('writing.could-not-open-the-results'), err)
  }
}

function stageLabel(key, fallbackMessage = '') {
  if (key === 'preparing') return t('writing.preparing')
  if (key === 'scoring') return t('writing.scoring')
  if (key === 'reviewing') return t('writing.preparing-detailed-feedback')
  if (key === 'completed') return t('writing.completed')
  if (key === 'failed') return t('writing.assessment-failed')
  if (typeof fallbackMessage === 'string' && fallbackMessage.trim()) return fallbackMessage.trim()
  return t('writing.assessing-2')
}

function applyStageFromPayload(data) {
  const stage = normalizeMap(data)
  const rawKey = typeof stage.name === 'string'
    ? stage.name
    : (typeof stage.stage === 'string' ? stage.stage : '')
  const key = mapStageKey(rawKey)
  const message = typeof stage.message === 'string' ? stage.message : statusMessage.value
  applyStage(key, message)
}

function mapStageKey(rawKey) {
  const key = String(rawKey || '').toLowerCase()
  if (!key) return currentStage.value
  if (['prepare', 'preparing', 'starting', 'start'].includes(key)) return 'preparing'
  if (['score', 'scoring', 'analysis', 'stage1', 'scoring_stage'].includes(key)) return 'scoring'
  if (['review', 'reviewing', 'stage2', 'detail', 'rewrite'].includes(key)) return 'reviewing'
  if (key === 'finalizing') return 'reviewing'
  if (['complete', 'completed', 'done', 'finish', 'finished'].includes(key)) return 'completed'
  return currentStage.value
}

function applyStage(stageKey, message) {
  const normalizedStage = mapStageKey(stageKey)
  currentStage.value = normalizedStage
  stageMessage.value = typeof message === 'string' && message.trim()
    ? message
    : stageLabel(normalizedStage)
  statusMessage.value = stageMessage.value
  fullResult.value.stage = normalizedStage
  const stageProgress = { preparing: 10, scoring: 45, reviewing: 80, completed: 100 }
  progress.value = Math.max(progress.value, stageProgress[normalizedStage] || 0)
}

function getStageClass(chip) {
  if (chip === currentStage.value) return 'active'
  if (currentStage.value === 'completed') return 'done'
  const order = ['preparing', 'scoring', 'reviewing', 'completed']
  if (order.indexOf(chip) < order.indexOf(currentStage.value)) return 'done'
  return ''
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

  const now = new Date()
  const time = `${String(now.getHours()).padStart(2, '0')}:${String(now.getMinutes()).padStart(2, '0')}:${String(now.getSeconds()).padStart(2, '0')}`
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

.typewriter-content {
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

.cursor-blink {
  display: inline-block;
  width: 1px;
  height: 1.1em;
  margin-left: 2px;
  vertical-align: text-bottom;
  background: var(--anth-ink);
  animation: evaluating-blink 1s steps(1) infinite;
}

@keyframes evaluating-blink {
  50% { opacity: 0; }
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

.progress-figure {
  margin: 20px 0 8px;
  color: var(--anth-ink-muted);
  font-family: var(--anth-font-serif);
  font-size: var(--anth-text-lg);
  font-variant-numeric: lining-nums tabular-nums;
}

.progress-figure span {
  color: var(--anth-ink-strong);
  font-size: 2.75rem;
  line-height: 1;
}

.progress-bar {
  height: 2px;
  background: var(--anth-rule);
}

.progress-bar-fill {
  height: 100%;
  background: var(--anth-ink);
  transition: width var(--anth-duration-slow) var(--anth-ease);
}

/* Stage: a word with a square marker. */
.stage-label {
  display: flex;
  align-items: center;
  gap: 8px;
  margin: 10px 0 0;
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
