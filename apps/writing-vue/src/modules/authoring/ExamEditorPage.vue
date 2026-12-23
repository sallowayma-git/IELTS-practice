<template>
  <div ref="root" class="exam-editor" @keydown="shortcut" @focusout="seal">
    <header class="page-header">
      <p class="page-header-kicker">
        <RouterLink :to="{ name: 'MyQuestions' }">{{ t('authoring.my-questions') }}</RouterLink>
      </p>
      <div class="page-header-top">
        <h1>{{ paper?.activity === 'listening' ? t('authoring.edit-listening') : t('authoring.edit-reading') }}</h1>
        <div v-if="paper" class="page-header-actions">
          <span class="section-meta" role="status">{{ t(`authoring.save-${status}`) }}</span>
          <button class="btn btn-ghost" type="button" :disabled="locked || !canUndo" @click="step('undo')">{{ t('authoring.undo') }}</button>
          <button class="btn btn-ghost" type="button" :disabled="locked || !canRedo" @click="step('redo')">{{ t('authoring.redo') }}</button>
          <span v-if="publishedAudioMissing" class="section-meta">{{ t('authoring.published-audio-missing') }}</span>
          <RouterLink v-else-if="latestAssetId" class="btn btn-secondary" :to="practiceRoute">{{ t('authoring.practise') }}</RouterLink>
          <button class="btn btn-primary" type="button" :disabled="locked || status === 'conflict'" @click="publish">
            {{ publishing ? t('authoring.publishing') : t('authoring.publish') }}
          </button>
        </div>
      </div>
      <p class="page-header-desc">{{ t('authoring.publish-help') }}</p>
    </header>

    <div v-if="message" class="inline-message inline-message-error" role="alert">{{ message }}</div>
    <div v-if="status === 'conflict'" class="inline-message inline-message-warning editor-banner" role="alert">
      <span>{{ t('authoring.conflict') }}</span>
      <button class="btn btn-secondary btn-sm" type="button" :disabled="locked" @click="reload">{{ t('authoring.reload') }}</button>
      <button class="btn btn-secondary btn-sm" type="button" :disabled="locked" @click="keepMine">{{ t('authoring.keep-mine') }}</button>
    </div>
    <div v-if="status === 'failed' || leaveTarget" class="inline-message inline-message-error editor-banner" role="alert">
      <span>{{ t('authoring.not-saved') }} {{ saveError }}</span>
      <button v-if="status === 'failed'" class="btn btn-secondary btn-sm" type="button" @click="saver.flush()">{{ t('authoring.retry') }}</button>
      <button v-if="leaveTarget" class="btn btn-danger-ghost btn-sm" type="button" @click="leaveAnyway">{{ t('authoring.leave-anyway') }}</button>
    </div>
    <div v-if="published && !publishedAudioMissing" class="inline-message inline-message-success editor-banner" role="status">
      <span>{{ t('authoring.published-now') }}</span>
      <RouterLink class="btn btn-link btn-sm" :to="practiceRoute">{{ t('authoring.practise') }}</RouterLink>
    </div>
    <div v-if="showProblems && problems.length" class="inline-message inline-message-error" role="alert">
      <p>{{ t('authoring.problems-title') }}</p>
      <ul class="editor-problems">
        <li v-for="(problem, index) in problems" :key="index">
          <button class="btn btn-link btn-sm" type="button" @click="jump(problem.path)">{{ describe(problem) }}</button>
        </li>
      </ul>
    </div>

    <p v-if="loading" role="status">{{ t('authoring.loading') }}</p>

    <div v-if="paper" class="editor-body" :inert="locked || null">
      <section class="card editor-meta">
        <label class="field editor-meta__title" data-path="title">
          <span class="field-label">{{ t('authoring.field-title') }}</span>
          <input class="input" type="text" :value="paper.title" @input="set('title', $event.target.value, true)" />
        </label>
        <label v-if="paper.activity === 'reading'" class="field" data-path="category">
          <span class="field-label">{{ t('authoring.field-category') }}</span>
          <select class="select" :value="paper.category ?? ''" @change="set('category', $event.target.value || null)">
            <option value="">{{ t('authoring.not-chosen') }}</option>
            <option v-for="category in ['P1', 'P2', 'P3']" :key="category" :value="category">{{ category }}</option>
          </select>
        </label>
        <label class="field" data-path="startNumber">
          <span class="field-label">{{ t('authoring.field-startNumber') }}</span>
          <input class="input" type="number" min="1" max="999" :value="paper.startNumber" @change="setStart($event.target)" />
        </label>
      </section>

      <PassageEditor v-if="paper.activity === 'reading'" />

      <section v-else class="card editor-audio" data-path="audio">
        <h2>{{ t('authoring.field-audio') }}</h2>
        <p v-if="paper.audio">{{ paper.audio.name }}</p>
        <p v-if="audioMissing" class="inline-message inline-message-warning">{{ t('authoring.audio-missing') }}</p>
        <div>
          <button class="btn btn-secondary" type="button" @click="pickAudio">
            {{ paper.audio ? t('authoring.change-audio') : t('authoring.choose-audio') }}
          </button>
        </div>
      </section>

      <section class="section" data-path="groups">
        <div class="section-head"><h2>{{ t('authoring.questions') }}</h2></div>
        <GroupEditor v-for="(group, index) in paper.groups" :key="group.id" :g="index" />
        <div class="editor-add">
          <label class="field">
            <span class="field-label">{{ t('authoring.task-type') }}</span>
            <select v-model="newType" class="select">
              <option v-for="type in taskTypes(paper.activity)" :key="type" :value="type">{{ t(`authoring.type-${type}`) }}</option>
            </select>
          </label>
          <button class="btn btn-secondary" type="button" @click="edit((current) => addGroup(current, newType))">
            {{ t('authoring.add-group') }}
          </button>
        </div>
      </section>
    </div>
  </div>
</template>

<script setup>
import { computed, onBeforeUnmount, onMounted, provide, ref, shallowRef } from 'vue'
import { useRouter } from 'vue-router'
import { authoringAction, pickExamAudio } from '@/api/authoring-repository.js'
import { formatUiError, t } from '@/i18n/index.js'
import { useDraftLeaveGuard } from '@/modules/reading-unified/composables/useDraftLeaveGuard.js'
import GroupEditor from './GroupEditor.vue'
import PassageEditor from './PassageEditor.vue'
import { addGroup, numbering, placedBlanks, pruneImages, setAt, taskTypes } from './paper.js'
import { locate, problemKey } from './problems.js'
import { createHistory, createSaver } from './session.js'

const props = defineProps({ examId: { type: String, required: true } })
const router = useRouter()

const root = ref(null)
const paper = shallowRef(null)
const loading = ref(true)
const message = ref('')
const status = ref('saved')
const saveError = ref('')
const problems = shallowRef([])
const showProblems = ref(false)
const audioMissing = ref(false)
const publishedAudioMissing = ref(false)
const latestAssetId = ref(null)
const publishing = ref(false)
const resolving = ref(false)
// While publishing or settling a conflict, nothing may edit the paper.
const locked = computed(() => publishing.value || resolving.value)
const published = ref(false)
const canUndo = ref(false)
const canRedo = ref(false)
const leaveTarget = ref('')
const newType = ref('single_choice')
let history = null
let saver = null
let discard = false

const numbers = computed(() => paper.value ? numbering(paper.value) : new Map())
const blanks = computed(() => paper.value ? placedBlanks(paper.value) : new Set())
const practiceRoute = computed(() => ({
  name: paper.value?.activity === 'listening' ? 'PracticeListening' : 'PracticeReading',
  params: { assetId: latestAssetId.value }
}))

function show(next) {
  paper.value = next
  canUndo.value = history.canUndo
  canRedo.value = history.canRedo
}

function changed(next) {
  published.value = false
  saver.change(next)
  show(next)
}

/** A file picker can finish after the lock started: say so and drop it. */
function refused() {
  if (locked.value) message.value = t('authoring.busy')
  return locked.value
}

function edit(change, key) {
  if (refused()) return
  const next = pruneImages(change(history.paper))
  if (next === history.paper) return
  message.value = ''
  changed(history.push(next, key))
}

provide('examEditor', { paper, numbers, blanks, edit, fail: (text) => { message.value = text } })

const set = (path, value, typing) => edit((current) => setAt(current, path, value), typing ? path : undefined)

function setStart(input) {
  const value = Math.min(999, Math.max(1, Math.floor(Number(input.value)) || 1))
  input.value = value
  set('startNumber', value)
}

function step(direction) {
  if (locked.value) return
  const before = history.paper
  const next = history[direction]()
  if (next !== before) changed(next)
}

const seal = () => history?.seal()

function shortcut(event) {
  if (!history || locked.value || !(event.ctrlKey || event.metaKey) || event.altKey) return
  const key = event.key.toLowerCase()
  if (key !== 'z' && key !== 'y') return
  event.preventDefault()
  step(key === 'y' || event.shiftKey ? 'redo' : 'undo')
}

function applyResult(result) {
  problems.value = result.problems
  audioMissing.value = result.audioMissing
  publishedAudioMissing.value = result.publishedAudioMissing
  latestAssetId.value = result.latestAssetId
}

function open(result) {
  history = createHistory(result.paper)
  applyResult(result)
  show(result.paper)
}

async function load() {
  try {
    const result = await authoringAction({ kind: 'get', id: props.examId })
    saver = createSaver({
      paper: result.paper,
      revision: result.revision,
      send: (revision, value) => authoringAction({ kind: 'save', id: props.examId, revision, paper: value }),
      onStatus: (next, error) => {
        status.value = next
        saveError.value = next === 'failed' ? formatUiError(error) : ''
        if (next === 'saved') leaveTarget.value = ''
      },
      onSaved: applyResult
    })
    open(result)
  } catch (error) {
    message.value = formatUiError(error)
  } finally {
    loading.value = false
  }
}

async function resolveConflict(apply) {
  message.value = ''
  resolving.value = true
  try {
    await apply(await authoringAction({ kind: 'get', id: props.examId }))
  } catch (error) {
    message.value = formatUiError(error)
  } finally {
    resolving.value = false
  }
}

const reload = () => resolveConflict((result) => {
  saver.reset(result.paper, result.revision)
  open(result)
})

const keepMine = () => resolveConflict((result) => saver.overwrite(result.revision))

async function pickAudio() {
  try {
    const picked = await pickExamAudio()
    if (!picked || refused()) return
    audioMissing.value = false
    set('audio', { file: picked.file, name: picked.name })
  } catch (error) {
    message.value = formatUiError(error)
  }
}

async function publish() {
  message.value = ''
  published.value = false
  showProblems.value = false
  publishing.value = true
  try {
    const result = await saver.publish((revision) => authoringAction({ kind: 'publish', id: props.examId, revision }))
    if (!result) return
    applyResult(result)
    published.value = true
  } catch (error) {
    // The saver has already shown a conflict.
    if (error.code === 'authoring.incomplete') {
      showProblems.value = true
      if (!problems.value.length) message.value = t(audioMissing.value ? 'authoring.audio-missing' : 'authoring.incomplete')
    } else if (error.code !== 'authoring.conflict') message.value = formatUiError(error)
  } finally {
    publishing.value = false
  }
}

function describe(problem) {
  const where = locate(problem.path, paper.value, numbers.value).map(([key, values]) => t(key, values)).join(' · ')
  const key = problemKey(problem.code)
  const what = t(key) === key ? t('authoring.problem-other') : t(key)
  return where ? `${where}: ${what}` : what
}

/** Scrolls to the field, or the nearest thing around it that is on screen. */
function jump(path) {
  const parts = path.split('.')
  let target = null
  while (parts.length && !target) {
    target = root.value.querySelector(`[data-path="${CSS.escape(parts.join('.'))}"]`)
    parts.pop()
  }
  if (!target) return
  target.scrollIntoView({ block: 'center' })
  const field = target.querySelector('input, select, textarea') ?? target.querySelector('button')
  field?.focus({ preventScroll: true })
}

async function guard(to) {
  if (discard || !saver || await saver.flush()) return true
  // Stay put: what is on screen is the only copy.
  leaveTarget.value = to?.fullPath ?? '/my-questions'
  return false
}

function leaveAnyway() {
  discard = true
  saver.stop()
  router.push(leaveTarget.value)
}

useDraftLeaveGuard(guard)
onMounted(load)
onBeforeUnmount(() => { if (!discard) void saver?.flush() })
</script>

<style scoped>
.exam-editor { display: flex; flex-direction: column; gap: var(--anth-space-4); width: 100%; max-width: var(--anth-shell-max); margin: 0 auto; padding-bottom: var(--anth-space-8); }
.exam-editor > .page-header { margin-bottom: 0; }
.editor-banner { display: flex; align-items: center; flex-wrap: wrap; gap: var(--anth-space-3); }
.editor-problems { max-height: 240px; margin: 0; padding-left: var(--anth-space-5); overflow-y: auto; }
.editor-body { display: flex; flex-direction: column; gap: var(--anth-space-6); }
.editor-body > .section { margin-top: 0; }
.editor-meta { display: flex; flex-wrap: wrap; gap: var(--anth-space-3); }
.editor-meta__title { flex: 1; min-width: 260px; }
.editor-audio { display: flex; flex-direction: column; gap: var(--anth-space-3); }
.editor-audio h2, .editor-audio p { margin: 0; }
.editor-add { display: flex; align-items: flex-end; flex-wrap: wrap; gap: var(--anth-space-3); }
.editor-add .field { min-width: 260px; }
</style>
