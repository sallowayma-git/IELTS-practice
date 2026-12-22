<template>
  <div class="sets-page">
    <header class="page-header has-rule">
      <div class="page-header-top">
        <div>
          <h1>{{ editing ? t(editing.id ? 'sets.edit-set' : 'sets.new-set') : t('sets.my-sets') }}</h1>
          <p class="page-header-desc">{{ t('sets.description') }}</p>
        </div>
        <div v-if="!editing" class="page-header-actions">
          <button type="button" class="btn btn-primary" @click="editing = {}">{{ t('sets.new-set') }}</button>
        </div>
      </div>
    </header>

    <SetEditor v-if="editing" :set="editing.id ? editing : null" @close="editing = null" @saved="saved" />

    <template v-else>
      <p v-if="error" class="inline-message inline-message-error" role="alert">
        {{ error }} <button type="button" class="btn btn-ghost btn-sm" @click="load">{{ t('sets.retry') }}</button>
      </p>
      <p v-if="!loaded && !error" class="section-meta">{{ t('sets.loading') }}</p>

      <section v-if="running.length" class="section">
        <div class="section-head"><h2>{{ t('sets.in-progress') }}</h2></div>
        <ul class="list sets-list">
          <li v-for="session in running" :key="session.id" class="list-row">
            <span />
            <span class="list-row-main">
              <span class="list-row-title">{{ session.title }}</span>
              <span class="list-row-meta"><span>{{ t('sets.progress', { done: doneCount(session.items), total: session.items.length }) }}</span></span>
            </span>
            <RouterLink class="btn btn-secondary btn-sm" :to="sessionRoute(session)">{{ t('sets.continue') }}</RouterLink>
          </li>
        </ul>
      </section>

      <p v-if="sets.some(set => set.items.some(item => item.audioMissing))" class="inline-message inline-message-warning">{{ t('sets.audio-help') }}</p>

      <section v-if="sets.length" class="section">
        <div class="section-head"><h2>{{ t('sets.all-sets') }}</h2></div>
        <ul class="list sets-list">
          <li v-for="set in sets" :key="set.id" class="list-row">
            <span />
            <span class="list-row-main">
              <span class="list-row-title">{{ set.title }}</span>
              <span class="list-row-meta">
                <span>{{ t('sets.papers', { count: set.items.length }) }}</span>
                <span v-if="set.items.some(item => item.missing)" class="tag tag-danger">{{ t('sets.replace-missing') }}</span>
                <span v-if="set.items.some(item => item.audioMissing)" class="tag tag-danger">{{ t('sets.audio-missing') }}</span>
              </span>
            </span>
            <span class="list-row-trail">
              <button type="button" class="btn btn-secondary btn-sm" :disabled="busy || set.items.some(isBlocked)" :aria-label="t('sets.start-named', { title: set.title })" @click="start(set)">{{ t('sets.start') }}</button>
              <button type="button" class="btn btn-ghost btn-sm" :aria-label="t('sets.edit-named', { title: set.title })" @click="editing = set">{{ t('sets.edit') }}</button>
              <button type="button" class="btn btn-danger-ghost btn-sm" :aria-label="t('sets.delete-named', { title: set.title })" @click="removing = set">{{ t('sets.delete') }}</button>
            </span>
          </li>
        </ul>
      </section>

      <div v-else-if="loaded" class="empty-state">
        <h3>{{ t('sets.empty') }}</h3>
        <p class="empty-state-desc">{{ t('sets.empty-help') }}</p>
        <RouterLink class="btn btn-secondary empty-state-action" :to="{ name: 'MyQuestions' }">{{ t('sets.go-my-questions') }}</RouterLink>
      </div>

      <section v-if="finished.length" class="section">
        <div class="section-head"><h2>{{ t('sets.finished') }}</h2></div>
        <ul class="list sets-list">
          <li v-for="session in finished" :key="session.id" class="list-row">
            <span />
            <span class="list-row-main">
              <span class="list-row-title">{{ session.title }}</span>
              <span class="list-row-meta">
                <span>{{ formatUiDate(session.endedAt, { dateStyle: 'medium' }) }}</span>
                <span>{{ t('sets.progress', { done: doneCount(session.items), total: session.items.length }) }}</span>
              </span>
            </span>
            <RouterLink class="btn btn-secondary btn-sm" :to="sessionRoute(session)">{{ t('sets.results') }}</RouterLink>
          </li>
        </ul>
      </section>
    </template>

    <ConfirmBox
      v-if="removing"
      :title="t('sets.delete-title', { title: removing.title })"
      :message="t('sets.delete-help')"
      :confirm-label="t('sets.delete')"
      :busy="busy"
      @close="removing = null"
      @confirm="remove"
    />
  </div>
</template>

<script setup>
import { computed, onMounted, ref } from 'vue'
import { useRouter } from 'vue-router'
import { formatUiDate, t } from '@/i18n/index.js'
import { practiceSetsAction } from '@/api/authoring-repository.js'
import ConfirmBox from './components/ConfirmBox.vue'
import SetEditor from './components/SetEditor.vue'
import { doneCount, errorKey, isBlocked } from './practiceSets.js'

const router = useRouter()
const sets = ref([])
const sessions = ref([])
const running = computed(() => sessions.value.filter(session => session.status === 'active'))
const finished = computed(() => sessions.value.filter(session => session.status !== 'active'))
const loaded = ref(false)
const busy = ref(false)
const error = ref('')
const editing = ref(null)
const removing = ref(null)

const sessionRoute = session => ({ name: 'PracticeSetSession', params: { sessionId: session.id } })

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
  const answer = await practiceSetsAction({ kind: 'list' })
  sets.value = answer.sets
  sessions.value = answer.sessions
  loaded.value = true
})

const start = set => attempt(async () => {
  const { session } = await practiceSetsAction({ kind: 'start', id: set.id })
  await router.push(sessionRoute(session))
})

async function remove() {
  const { id } = removing.value
  await attempt(() => practiceSetsAction({ kind: 'delete', id }))
  removing.value = null
  if (!error.value) await load()
}

function saved() {
  editing.value = null
  void load()
}

onMounted(load)
</script>

<style scoped>
.sets-page .sets-list { margin: 0; padding: 0; list-style: none; }
</style>
