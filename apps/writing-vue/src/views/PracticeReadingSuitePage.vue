<template>
  <div class="reading-suite-page" data-reading-suite-page>
    <header class="suite-header">
      <div>
        <span class="eyebrow">{{ listening ? 'Listening Suite' : 'Reading Suite' }}</span>
        <h1>{{ suite?.status === 'completed' ? t('reading.set-results') : suite?.status === 'active' ? (listening ? t('listening.suite-continue') : t('reading.continue-reading-set')) : t('reading.set-record') }}</h1>
        <p>{{ headerSummary }}</p>
      </div>
      <div class="suite-actions">
        <router-link v-if="suite?.aggregate.submittedPassages && !scoresWithheld" class="btn btn-primary" data-suite-review-open :to="{name:'PracticeReadingSuiteReview',params:{sessionId}}">{{ t('history.review-full-set-2') }}</router-link>
        <button v-if="suite?.status === 'active' && suite.canCancel !== false && !unavailableVersion" class="btn btn-secondary" type="button" data-suite-end :disabled="closing || loading" @click="closeSuite">{{ closing ? t('reading.suite-ending') : t('reading.end-this-set') }}</button>
        <button v-if="listening && suite.status === 'completed'" class="btn btn-secondary" type="button" data-listening-suite-redo :disabled="restarting || loading" @click="restartSuite">{{ restarting ? t('reading.creating-practice') : t('reading.redo-this-set') }}</button>
        <HistoryExitLink class="btn btn-secondary" :fallback="listening ? '/listening' : '/library'">{{ listening ? t('listening.back-to-the-listening-library') : t('reading.back-to-the-practice-library') }}</HistoryExitLink>
        <button class="btn btn-secondary" type="button" :disabled="loading" @click="loadSuite()">
          {{ loading ? t('reading.syncing') : t('reading.refresh') }}
        </button>
      </div>
    </header>

    <div v-if="error" class="inline-message inline-message-error" role="alert" aria-live="assertive">
      <span>{{ error }}</span>
      <button class="btn-text" type="button" :disabled="loading || closing || restarting" @click="retryError">{{ t('history.retry') }}</button>
    </div>
    <div v-if="unavailableVersion" class="surface suite-summary" role="status" data-suite-version-unavailable>
      <strong>{{ t('reading.this-set-uses-an-older-version') }}</strong>
      <p>{{ t('reading.view-your-saved-answers-below-or') }}</p>
      <div class="suite-actions">
        <button v-if="suite.status === 'active' && suite.canCancel !== false" class="btn btn-secondary" type="button" :disabled="closing" @click="closeSuite">{{ closing ? t('reading.suite-ending') : t('reading.end-this-set') }}</button>
        <router-link class="btn btn-primary" :to="{ name: listening ? 'ListeningLibrary' : 'PracticeLibrary' }">{{ t('reading.back-to-the-library-to-build') }}</router-link>
      </div>
    </div>

    <p v-if="suite?.status === 'active' && suite.sentAssetIds?.length" class="surface suite-summary" role="status">{{ t('reading.suite-answers-sent') }}</p>

    <div v-if="loading" class="surface loading" role="status" aria-live="polite" aria-busy="true">{{ t('reading.loading-the-set-2') }}</div>

    <div v-else-if="!suite && !error" class="surface suite-empty-state" role="status">
      <p>{{ t('reading.this-set-record-is-unavailable') }}</p>
      <HistoryExitLink class="btn btn-secondary" fallback="/library">{{ t('reading.back-to-the-practice-library') }}</HistoryExitLink>
    </div>

    <section v-if="!loading && suite" class="suite-workspace">
      <aside class="surface suite-summary" data-reading-suite-summary>
        <span class="panel-label">{{ modeLabel }}</span>
        <h2>{{ suite.sequence.map(entry => entry.category).join(' · ') }}</h2>
        <div class="summary-grid">
          <div>
            <span>{{ t('reading.status') }}</span>
            <strong>{{ getStatusLabel(suite.status) }}</strong>
          </div>
          <div>
            <span>{{ t('reading.progress') }}</span>
            <strong>{{ suite.aggregate.submittedPassages }}/{{ suite.aggregate.totalPassages }}</strong>
          </div>
          <div>
            <span>{{ t('reading.accuracy') }}</span>
            <strong>{{ suite.status === 'completed' ? `${suite.aggregate.percentage}%` : t('reading.available-after-submission') }}</strong>
          </div>
          <div>
            <span>{{ t('reading.total-score') }}</span>
            <strong>{{ suite.status === 'completed' ? `${suite.aggregate.correct}/${suite.aggregate.totalQuestions}` : '—' }}</strong>
          </div>
        </div>
        <p>{{ t('reading.time-spent-answering') }} {{ Math.floor((suite.workflow ? suite.workflow.elapsedMs / 1000 : suite.aggregate.duration) / 60) }} {{ t('reading.minutes') }}</p>
        <button
          v-if="currentPassage"
          class="btn btn-primary"
          type="button"
          data-reading-suite-start-current
          @click="openPassage(currentPassage)"
        >
          {{ listening ? t('listening.suite-continue-part') : t('reading.continue-this-passage') }}
        </button>
      </aside>

      <main class="surface suite-passages">
        <div class="section-head">
          <span class="panel-label">{{ listening ? 'Parts' : 'Passages' }}</span>
          <strong>{{ modeLabel }} · {{ scopeLabel }}</strong>
        </div>
        <article
          v-for="entry in suite.sequence"
          :key="entry.assetId"
          class="passage-row"
          :class="[`passage-row--${entry.status}`]"
          :data-reading-suite-passage="entry.assetId"
          :data-reading-suite-current="entry.index === suite.currentIndex && suite.status === 'active' ? 'true' : 'false'"
        >
          <div class="passage-index">{{ entry.category || `P${entry.index + 1}` }}</div>
          <div class="passage-main">
            <div class="passage-meta">
              <span>{{ getPassageStatusLabel(entry.status) }}</span>
              <span v-if="suite.workflow">{{ suite.workflow.passages[entry.index]?.questionCount }} {{ t('listening.questions') }}</span>
            </div>
            <h2>{{ entry.title }}</h2>
            <p>{{ entry.loadError || formatPassageScore(entry) }}</p>
          </div>
          <div class="passage-actions">
            <button
              v-if="!unavailableVersion && entry.status !== 'submitted' && canOpenSuitePart(suite, entry.index)"
              class="btn btn-primary"
              type="button"
              @click="openPassage(entry)"
            >
              {{ t('reading.start') }}
            </button>
            <button
              v-else-if="entry.status === 'submitted' && passageSessionId(entry) && !scoresWithheld"
              class="btn btn-secondary"
              type="button"
              @click="openReview(entry)"
            >
              {{ t('reading.review') }}
            </button>
            <button v-else-if="entry.missingSnapshot" type="button" class="btn btn-secondary" @click="loadSuite(true)">{{ t('reading.retry-loading') }}</button>
            <span v-else class="passage-lock">{{ ended && entry.status !== 'submitted' ? t('reading.suite-part-unfinished') : scoresWithheld && entry.status === 'submitted' ? t('reading.submitted-2') : entry.assetVersionUnavailable ? t('reading.older-version-unavailable') : entry.status === 'submitted' ? t('reading.original-record-unavailable') : unavailableVersion ? t('reading.original-answers-kept') : listening ? t('listening.suite-waiting-for-part') : t('reading.waiting-for-the-previous-passage-2') }}</span>
          </div>
          <details v-if="savedDrafts[entry.assetId]" class="passage-main">
            <summary>{{ t('reading.view-saved-answers') }}</summary>
            <LocalPracticeRecord :record="savedDrafts[entry.assetId]" />
          </details>
        </article>
      </main>
    </section>
  </div>
</template>

<script setup>
import { t } from '../i18n/index.js'
import { computed, onMounted, ref, watch } from 'vue'
import LocalPracticeRecord from '@/components/LocalPracticeRecord.vue'
import HistoryExitLink from '@/modules/history/components/HistoryExitLink.vue'
import { useRoute, useRouter } from 'vue-router'
import { canOpenSuitePart, endSuite, suiteProgress } from '@/modules/practice-library/suiteLock.js'
import { suiteWorkflow } from '@/api/commands.js'
import { getOpenReadingDraft } from '@/api/reading-repository.js'
import { getHistoryDetail } from '@/api/history-repository.js'
import { restartSuite as restartPracticeSuite } from '@/modules/practice-library/startSuite.js'

const props = defineProps({
  sessionId: {
    type: String,
    required: true
  }
})

const router = useRouter()
const route = useRoute()
const suite = ref(null)
const loading = ref(false)
const error = ref('')
const closing = ref(false)
const savedDrafts = ref({})
const restarting = ref(false)
let suiteLoadGeneration = 0
let redoKey = ''
const listening = computed(() => suite.value?.activity === 'listening')
// A running simulation shows no score until the whole paper is in.
const scoresWithheld = computed(() => suite.value?.status === 'active' && suite.value.flowMode === 'simulation' && Boolean(suite.value.workflow))
const modeLabel = computed(() => ({ simulation: t('reading.exam-simulation'), classic: t('reading.classic-practice'), stationary: listening.value ? t('listening.suite-review-after-each-part') : t('reading.review-after-each-passage') })[suite.value?.flowMode] || (listening.value ? t('listening.suite-set') : t('reading.reading-set')))
const scopeLabel = computed(() => suite.value?.workflow?.selectionMode === 'custom' ? t('reading.build-a-set') : listening.value ? t('listening.suite-random') : ({ all: t('listening.all-frequencies'), high: t('reading.high-frequency-only'), high_medium: t('reading.high-and-next-highest-frequency'), custom: t('reading.build-a-set') })[suite.value?.frequencyScope])
// An ended set takes no more answers: what was never sent stays unfinished.
const ended = computed(() => ['cancelled', 'interrupted'].includes(suite.value?.status))
const unavailableVersion = computed(() => suite.value?.sequence.some(entry => entry.assetVersionUnavailable))

const currentPassage = computed(() => {
  if (!suite.value || suite.value.status !== 'active' || unavailableVersion.value) {
    return null
  }
  return suite.value.sequence?.find((entry) => entry.index === suite.value.currentIndex && entry.status !== 'submitted') || null
})

const headerSummary = computed(() => {
  if (!suite.value) {
    return t('listening.suite-overview-summary')
  }
  return t('reading.submitted', { p0: (suite.value.aggregate.submittedPassages), p1: (suite.value.aggregate.totalPassages), p2: (suite.value.status === 'completed' ? ` · ${suite.value.aggregate.percentage}%` : t('reading.saved-answers-suffix')) })
})

onMounted(() => {
  loadSuite()
})

watch(() => props.sessionId, () => {
  redoKey = ''
  loadSuite()
})

// "Retry" repeats whatever failed, not just the page load.
let retryFailed = null
function retryError() {
  return (retryFailed || loadSuite)()
}

async function loadSuite(fillMissing = false) {
  retryFailed = null
  const generation = ++suiteLoadGeneration
  const normalizedSessionId = String(props.sessionId || '').trim()
  if (!normalizedSessionId) {
    loading.value = false
    error.value = t('reading.a-set-session-id-is-required')
    return
  }
  loading.value = true
  error.value = ''
  savedDrafts.value = {}
  try {
    const current = await suiteWorkflow.get(normalizedSessionId, { fillMissing })
    if (generation !== suiteLoadGeneration) return
    const selected = current?.sequence[Number(route.query.part)]
    if (selected?.status === 'submitted' && canOpenSuitePart(current, selected.index)) {
      await router.replace({ name: 'PracticeReadingSuiteReview', params: { sessionId: normalizedSessionId },
        query: { ...route.query, suiteSessionId: normalizedSessionId } })
      return
    }
    suite.value = current
    if (unavailableVersion.value) {
      const results = await Promise.allSettled(current.sequence
        .filter(entry => entry.status !== 'submitted')
        // A saved listening part already carries its attempt id.
        .filter(entry => current.activity !== 'listening' || entry.attemptId)
        .map(async entry => [entry.assetId, current.activity === 'listening'
          ? (await getHistoryDetail(entry.attemptId)).detail.attempt
          : (await getOpenReadingDraft(entry.assetId, normalizedSessionId)).attempt]))
      if (generation !== suiteLoadGeneration) return
      savedDrafts.value = Object.fromEntries(results.filter(result => result.status === 'fulfilled').map(result => result.value))
      if (results.some(result => result.status === 'rejected')) error.value = t('reading.some-saved-answers-could-not-be')
    }
  } catch (loadError) {
    if (generation !== suiteLoadGeneration) return
    console.error('加载套题失败:', loadError)
    suite.value = null
    error.value = loadError?.message
      ? t('reading.could-not-load-the-reading-set-2', { p0: (loadError.message) })
      : t('reading.could-not-load-the-reading-set-3')
  } finally {
    if (generation === suiteLoadGeneration) loading.value = false
  }
}

async function closeSuite() {
  if (suite.value?.status !== 'active' || suite.value.canCancel === false || closing.value || loading.value) return
  const sessionId = suite.value.sessionId
  closing.value = true
  error.value = ''
  try {
    const cancelled = await endSuite(suite.value, {
      cancel: suiteWorkflow.cancel, confirm: message => window.confirm(message), ask: !unavailableVersion.value
    })
    if (!cancelled) return
    if (suite.value?.sessionId === sessionId) suite.value = cancelled
  } catch (failure) {
    if (suite.value?.sessionId === sessionId) error.value = t('reading.could-not-end-the-set', { p0: (failure.message) })
    retryFailed = ['conflict', 'outcome_unknown'].includes(failure.kind) ? loadSuite : closeSuite
  } finally {
    closing.value = false
  }
}

async function openPassage(entry) {
  if (!suite.value || !entry?.assetId) return
  if (suite.value.workflow) {
    try {
      const current = suite.value.sequence[suite.value.currentIndex]
      const position = suite.value.workflow.passages[suite.value.currentIndex]?.position || null
      suite.value = await suiteWorkflow.progress(suiteProgress(suite.value, current.assetId, entry.index, position), suite.value.updatedAt, suite.value)
    } catch (failure) {
      error.value = failure.message
      // A lost reply may have advanced the session. Reload before a new choice.
      retryFailed = loadSuite
      return
    }
  }
  router.push({
    name: listening.value ? 'PracticeListening' : 'PracticeReading',
    params: { assetId: entry.assetId },
    query: { suiteSessionId: suite.value.sessionId }
  })
}

async function restartSuite() {
  if (!listening.value || suite.value.status !== 'completed' || restarting.value) return
  restarting.value = true
  error.value = ''
  const { sessionId } = suite.value
  try {
    redoKey ||= `suite-redo-${crypto.randomUUID()}`
    const target = await restartPracticeSuite(suite.value, redoKey)
    if (props.sessionId !== sessionId) return
    await router.push(target)
  } catch (failure) {
    if (props.sessionId === sessionId) { error.value = failure.message; retryFailed = restartSuite }
  } finally {
    restarting.value = false
  }
}

function openReview(entry) {
  const sessionId = passageSessionId(entry)
  if (!entry?.assetId || !sessionId) return
  router.push({
    name: 'PracticeReadingSuiteReview',
    params: { sessionId: suite.value.sessionId },
    query: { part: String(entry.index), suiteSessionId: suite.value.sessionId }
  })
}

function passageSessionId(entry) {
  return String(entry?.sessionId || entry?.attemptId || entry?.attempt_id || '').trim()
}

function getStatusLabel(status) {
  if (status === 'completed') return t('reading.completed')
  if (status === 'cancelled') return t('reading.cancelled')
  if (status === 'interrupted') return t('reading.interrupted')
  return t('reading.in-progress')
}

function getPassageStatusLabel(status) {
  if (status === 'submitted') return t('reading.submitted-2')
  if (ended.value) return t('reading.suite-part-unfinished')
  if (status === 'active') return listening.value ? t('listening.suite-current-part') : t('reading.current-passage')
  return t('reading.not-started')
}

function formatPassageScore(entry) {
  const score = scoresWithheld.value ? null : entry?.scoreInfo
  if (!score && ended.value && entry?.status !== 'submitted') return t('reading.suite-part-unfinished')
  if (!score) return listening.value ? t('listening.suite-score-after-submitting-part') : t('reading.available-after-submitting-this-passage')
  return `${score.correct}/${score.totalQuestions} · ${score.percentage}%`
}
</script>

<style scoped>
.reading-suite-page {
  display: grid;
  gap: 20px;
  animation: rise-in 0.45s var(--ease-smooth);
}

.suite-header {
  display: flex;
  align-items: flex-end;
  justify-content: space-between;
  gap: 24px;
  padding: 10px 2px 4px;
}

.suite-header h1 {
  margin-top: 6px;
  font-size: clamp(1.85rem, 2.6vw, 3rem);
}

.suite-header p {
  max-width: 760px;
  margin-top: 8px;
  color: var(--text-secondary);
}

.eyebrow,
.panel-label {
  color: var(--primary-color);
  font-size: 0.76rem;
  font-weight: 700;
  letter-spacing: 0.14em;
  text-transform: uppercase;
}

.suite-actions {
  display: flex;
  flex-wrap: wrap;
  gap: 10px;
}

.suite-workspace {
  display: grid;
  grid-template-columns: minmax(260px, 0.3fr) minmax(0, 1fr);
  gap: 20px;
  align-items: start;
}

.suite-summary,
.suite-passages {
  padding: 22px;
}

.suite-summary {
  position: sticky;
  top: 92px;
  display: grid;
  gap: 18px;
}

.suite-summary h2 {
  overflow-wrap: anywhere;
  font-family: var(--font-family-base);
  font-size: 1rem;
}

.summary-grid {
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  gap: 10px;
}

.summary-grid > div {
  min-width: 0;
  padding: 10px;
  border: 1px solid var(--lg-border-subtle);
  border-radius: var(--radius-md);
  background: var(--anth-surface);
}

.summary-grid span,
.passage-meta,
.passage-lock {
  color: var(--text-muted);
  font-size: 0.78rem;
}

.summary-grid strong {
  display: block;
  margin-top: 3px;
  overflow-wrap: anywhere;
}

.section-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 16px;
  margin-bottom: 14px;
}

.section-head strong {
  color: var(--text-secondary);
  font-size: 0.88rem;
}

.passage-row {
  display: grid;
  grid-template-columns: 56px minmax(0, 1fr) auto;
  gap: 16px;
  align-items: center;
  padding: 16px 0;
  border-bottom: 1px solid var(--lg-border-subtle);
}

.passage-row:last-child {
  border-bottom: 0;
}

.passage-index {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  min-height: 42px;
  border-radius: var(--radius-md);
  color: var(--atlas-accent-strong);
  background: var(--atlas-accent-soft);
  font-weight: 800;
}

.passage-main {
  display: grid;
  gap: 5px;
  min-width: 0;
}

.passage-meta {
  display: flex;
  flex-wrap: wrap;
  gap: 8px;
}

.passage-main h2 {
  overflow-wrap: anywhere;
  font-family: var(--font-family-base);
  font-size: 1.02rem;
  font-weight: 700;
}

.passage-main p {
  color: var(--text-secondary);
}

.passage-actions {
  display: flex;
  justify-content: flex-end;
}

.passage-row--active .passage-index {
  color: var(--text-inverse);
  background: var(--primary-color);
}

.passage-row--submitted .passage-index {
  color: var(--text-inverse);
  background: var(--success-color);
}

@media (max-width: 980px) {
  .suite-header,
  .suite-workspace,
  .passage-row {
    grid-template-columns: 1fr;
  }

  .suite-header {
    align-items: stretch;
    flex-direction: column;
  }

  .suite-summary {
    position: static;
  }

  .passage-actions {
    justify-content: flex-start;
  }
}
</style>
