<template>
  <div class="set-session-page">
    <header class="page-header has-rule">
      <div class="page-header-top">
        <div>
          <p class="page-header-kicker">{{ t('sets.my-sets') }}</p>
          <h1>{{ session?.title || t('sets.set') }}</h1>
          <p v-if="session" class="page-header-desc">{{ statusText }}</p>
        </div>
        <div class="page-header-actions">
          <RouterLink class="btn btn-secondary" :to="{ name: 'PracticeSets' }">{{ t('sets.back') }}</RouterLink>
          <button v-if="active" type="button" class="btn btn-ghost" @click="ending = true">{{ t('sets.end') }}</button>
          <button v-if="next" type="button" class="btn btn-primary" :disabled="busy || needsRecording(next)" @click="openItem(next)">
            {{ t(next.openedAt ? 'sets.continue-next' : 'sets.start-next', { number: next.position + 1 }) }}
          </button>
        </div>
      </div>
    </header>

    <p v-if="error" class="inline-message inline-message-error" role="alert">
      {{ error }} <button type="button" class="btn btn-ghost btn-sm" @click="load">{{ t('sets.retry') }}</button>
    </p>
    <p v-if="!session && !error" class="section-meta">{{ t('sets.loading') }}</p>
    <p v-if="lacksRecording" class="inline-message inline-message-warning">
      {{ t('sets.audio-help-run') }}
      <RouterLink class="btn btn-ghost btn-sm" :to="{ name: 'MyQuestions' }">{{ t('sets.go-my-questions') }}</RouterLink>
    </p>

    <section v-if="summary" class="section">
      <div class="section-head"><h2>{{ t('sets.results') }}</h2></div>
      <div class="panel">
        <p v-for="row in summary.marked" :key="row.activity" class="set-result">
          <span>{{ t(ACTIVITY_KEYS[row.activity]) }}</span>
          <span class="t-num">{{ t('sets.correct', { correct: row.correct, total: row.total }) }}</span>
        </p>
        <p v-for="essay in summary.essays" :key="essay.item.position" class="set-result">
          <span>{{ essay.item.title }}</span>
          <span class="t-num">{{ essay.band === null ? t('sets.no-score') : t('sets.band', { band: essay.band }) }}</span>
        </p>
        <p v-if="!summary.marked.length && !summary.essays.length" class="section-meta">{{ t('sets.no-results') }}</p>
      </div>
    </section>

    <section v-if="session" class="section">
      <div class="section-head"><h2>{{ t('sets.in-this-set') }}</h2></div>
      <ol class="list set-members">
        <li v-for="item in session.items" :key="item.position" class="list-row">
          <span class="t-num">{{ item.position + 1 }}</span>
          <span class="list-row-main">
            <span class="list-row-title" :title="item.title">{{ item.title }}</span>
            <span class="list-row-meta">
              <span>{{ t(ACTIVITY_KEYS[item.activity]) }}</span>
              <span :class="['tag', isDone(item) ? 'tag-success' : 'tag-neutral']">{{ t(STATE_KEYS[itemState(item)]) }}</span>
              <span v-if="active && needsRecording(item)" class="tag tag-danger">{{ t('sets.audio-missing') }}</span>
              <span v-if="scoreText(item)" class="t-num">{{ scoreText(item) }}</span>
            </span>
          </span>
          <span class="list-row-trail">
            <RouterLink v-if="reviewRoute(item)" class="btn btn-secondary btn-sm" :to="reviewRoute(item)" :aria-label="t('sets.review-named', { title: item.title })">{{ t('sets.review') }}</RouterLink>
            <button v-else-if="active && !isDone(item)" type="button" class="btn btn-secondary btn-sm" :disabled="busy || needsRecording(item)" :aria-label="t('sets.open-named', { title: item.title })" @click="openItem(item)">{{ t('sets.open') }}</button>
          </span>
        </li>
      </ol>
    </section>

    <ConfirmBox
      v-if="ending"
      :title="t('sets.end-title')"
      :message="t('sets.end-help')"
      :confirm-label="t('sets.end')"
      :busy="busy"
      @close="ending = false"
      @confirm="end"
    />
  </div>
</template>

<script setup>
import { computed, ref, watch } from 'vue'
import { useRouter } from 'vue-router'
import { t } from '@/i18n/index.js'
import { practiceSetsAction } from '@/api/authoring-repository.js'
import ConfirmBox from './components/ConfirmBox.vue'
import {
  ACTIVITY_KEYS, STATE_KEYS, doneCount, errorKey, isDone, itemState,
  needsRecording, nextItem, practiceRoute, reviewRoute, summarize
} from './practiceSets.js'

const props = defineProps({ sessionId: { type: String, required: true } })
const router = useRouter()
const session = ref(null)
const busy = ref(false)
const error = ref('')
const ending = ref(false)

const active = computed(() => session.value?.status === 'active')
const next = computed(() => active.value ? nextItem(session.value.items) : null)
const summary = computed(() => session.value && !active.value ? summarize(session.value.items) : null)
const lacksRecording = computed(() => active.value && session.value.items.some(needsRecording))
const statusText = computed(() => {
  const { status, items } = session.value
  if (status === 'completed') return t('sets.all-done')
  if (status === 'cancelled') return t('sets.ended')
  return t('sets.progress', { done: doneCount(items), total: items.length })
})

function scoreText(item) {
  if (item.activity === 'writing') {
    if (!isDone(item)) return ''
    return item.scoreValue === null ? t('sets.no-score') : t('sets.band', { band: item.scoreValue })
  }
  if (item.correctCount === null || !item.questionCount) return ''
  return t('sets.correct', { correct: item.correctCount, total: item.questionCount })
}

async function attempt(work) {
  busy.value = true
  error.value = ''
  try {
    await work()
  } catch (failure) {
    error.value = t(errorKey(failure.code))
  } finally {
    busy.value = false
  }
}

const load = () => attempt(async () => {
  session.value = (await practiceSetsAction({ kind: 'session', id: props.sessionId })).session
})

const openItem = item => attempt(async () => {
  const answer = await practiceSetsAction({ kind: 'open', sessionId: props.sessionId, position: item.position })
  session.value = answer.session
  // Linking during the call may have found this member already submitted.
  const current = answer.session.items[item.position]
  if (!isDone(current)) await router.push(practiceRoute(current))
})

async function end() {
  await attempt(async () => {
    session.value = (await practiceSetsAction({ kind: 'cancel', sessionId: props.sessionId })).session
  })
  ending.value = false
}

watch(() => props.sessionId, () => {
  session.value = null
  void load()
}, { immediate: true })
</script>

<style scoped>
.set-session-page .set-members { margin: 0; padding: 0; list-style: none; }
.set-result { display: flex; justify-content: space-between; gap: var(--anth-space-3); margin: var(--anth-space-2) 0; }
</style>
