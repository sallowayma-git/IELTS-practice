<script setup>
import { t, formatUiError } from '../i18n/index.js'
import { computed, onBeforeUnmount, ref, watch } from 'vue'
import { useRouter } from 'vue-router'
import { evaluate } from '@/api/client.js'
import {
  WRITING_SIMULATION_TASKS as tasks,
  WRITING_SIMULATION_TASK_LABELS as labels,
  WRITING_SIMULATION_STATUS as statusLabels
} from '@/modules/writing/writingSimulationRoutes.js'
import { useWritingSimulation } from '@/modules/writing/useWritingSimulation.js'
import { useDraftLeaveGuard } from '@/modules/reading-unified/composables/useDraftLeaveGuard.js'

const props = defineProps({ simulationId: { type: String, required: true } })
const router = useRouter()
const { session, drafts, remainingMs, loading, refreshing, saving, submitting, canEdit,
  canSubmit, loadError, writeError, hasChanges, conflicts, refresh, editDraft, resolveConflict,
  flushDrafts, finish, canLeave
} = useWritingSimulation(() => props.simulationId)
const activeTask = ref('task1')
const confirming = ref(false)
const evaluatingTask = ref('')
const evaluationError = ref('')
let active = true

const slot = computed(() => session.value?.[activeTask.value] ?? null)
const timeLeft = computed(() => {
  const seconds = Math.ceil(remainingMs.value / 1000)
  return `${String(Math.floor(seconds / 60)).padStart(2, '0')}:${String(seconds % 60).padStart(2, '0')}`
})
const wordCount = (value) => (value.trim().match(/\S+/gu) || []).length

function switchTask(task) {
  if (task === activeTask.value) return
  activeTask.value = task
  if (hasChanges.value) void flushDrafts()
}

function confirmSubmission() {
  confirming.value = false
  void finish()
}

const retryable = new Set(['failed', 'interrupted', 'cancelled'])
function evaluationButton(slot) {
  if (slot.status === 'completed') return t('writing.view-results')
  if (slot.status === 'reviewing') return t('writing.view-assessment')
  return retryable.has(slot.status) ? t('writing.retry-assessment-2') : t('writing.start-assessment')
}

async function openEvaluation(task) {
  const item = session.value?.[task]
  if (!session.value?.submittedAt || !item?.attemptId || item.wordCount <= 0 ||
      item.status === 'unanswered' || evaluatingTask.value) return
  const simulationId = props.simulationId
  const target = {
    name: item.status === 'completed' ? 'Result' : 'Evaluating',
    params: { sessionId: item.attemptId },
    query: { writingSimulation: simulationId }
  }
  evaluatingTask.value = task
  evaluationError.value = ''
  try {
    if (target.name === 'Evaluating' && item.status !== 'reviewing') {
      const retry = retryable.has(item.status)
      await evaluate.retry({
        sessionId: item.attemptId,
        taskType: item.taskType,
        ...(retry ? { retryOf: item.evaluationId } : { idempotencyKey: `simulation-${simulationId}-${task}` })
      })
    }
    if (active && props.simulationId === simulationId) await router.push(target)
  } catch (failure) {
    if (active && props.simulationId === simulationId) {
      evaluationError.value = formatUiError(failure, 'writing.could-not-start-the-assessment-you-can')
      await refresh()
    }
  } finally {
    if (active && props.simulationId === simulationId) evaluatingTask.value = ''
  }
}

watch(() => props.simulationId, () => {
  activeTask.value = 'task1'
  confirming.value = false
  evaluatingTask.value = ''
  evaluationError.value = ''
})
watch(canSubmit, (allowed) => { if (!allowed) confirming.value = false })
useDraftLeaveGuard(canLeave)
onBeforeUnmount(() => { active = false })
</script>

<template>
  <div class="writing-simulation-page">
    <header class="page-header has-rule">
      <div class="page-header-top">
        <h1>{{ t('writing.full-writing-simulation') }}</h1>
        <router-link :to="{ name: 'WritingSimulationLibrary' }" class="btn btn-secondary">{{ t('writing.back-to-simulation-history') }}</router-link>
      </div>
    </header>

    <p v-if="loading" class="section-meta" role="status">{{ t('writing.restoring-simulation-state') }}</p>
    <div v-if="loadError" class="inline-message inline-message-error">
      <p role="alert">{{ loadError }}</p>
      <button type="button" class="btn btn-secondary btn-sm" :disabled="refreshing" @click="refresh">{{ t('writing.retry-loading') }}</button>
    </div>

    <template v-if="session && !session.submittedAt">
      <div class="card simulation-toolbar">
        <div class="simulation-tasks" role="group" :aria-label="t('writing.choose-a-writing-task')">
          <button v-for="task in tasks" :key="task" type="button" class="btn btn-secondary" :aria-pressed="task === activeTask"
            :disabled="submitting || !session[task]" @click="switchTask(task)">{{ labels[task] }}</button>
        </div>
        <div class="simulation-tasks">
          <span>{{ t('writing.time-remaining') }} <strong class="t-num" role="timer" :aria-label="t('writing.time-remaining-2') + timeLeft">{{ timeLeft }}</strong></span>
          <button type="button" class="btn btn-primary" :disabled="!canSubmit" @click="confirming = true">{{ t('writing.submit-both-tasks') }}</button>
        </div>
      </div>
      <p v-if="!canEdit && !submitting && !loadError" class="section-meta" role="status">{{ t('writing.checking-submission-status') }}</p>
      <div v-if="writeError" class="inline-message inline-message-error">
        <p role="alert">{{ writeError }}</p>
        <button v-if="hasChanges" type="button" class="btn btn-secondary btn-sm"
          :disabled="!canEdit || saving" @click="flushDrafts">{{ t('writing.retry-save') }}</button>
      </div>
      <div v-for="task in conflicts" :key="task" class="card simulation-pane">
        <p role="alert">{{ labels[task] }} {{ t('writing.has-a-newer-saved-draft-your-text') }}</p>
        <details>
          <summary>{{ t('writing.view') }} {{ labels[task] }} {{ t('writing.saved-draft') }}</summary>
          <p class="simulation-text" lang="en">{{ session[task]?.contentText || t('writing.the-saved-draft-is-empty') }}</p>
        </details>
        <div class="simulation-tasks">
          <button type="button" class="btn btn-secondary" :disabled="!canEdit"
            @click="resolveConflict(task, false)">{{ t('writing.use') }} {{ labels[task] }} {{ t('writing.saved-draft') }}</button>
          <button type="button" class="btn btn-secondary" :disabled="!canEdit"
            @click="resolveConflict(task, true)">{{ t('writing.save') }} {{ labels[task] }} {{ t('writing.current-text') }}</button>
        </div>
      </div>
      <div v-if="slot" class="simulation-workspace">
        <section class="card simulation-pane" aria-labelledby="simulation-prompt-title">
          <h2 id="simulation-prompt-title">{{ labels[activeTask] }} {{ t('writing.question') }}</h2>
          <p class="simulation-text" lang="en">{{ slot.promptText }}</p>
          <img v-if="slot.chartImage" :src="slot.chartImage" :alt="t('writing.task-1-question-chart')" class="simulation-chart">
        </section>
        <section class="card simulation-pane" aria-labelledby="simulation-draft-title">
          <h2 id="simulation-draft-title">{{ labels[activeTask] }} {{ t('writing.draft') }}</h2>
          <textarea class="textarea simulation-textarea" :aria-label="labels[activeTask] + t('writing.draft-2')"
            lang="en" rows="17" :disabled="!canEdit" :value="drafts[activeTask]"
            @input="editDraft(activeTask, $event.target.value)" />
          <p class="section-meta">
            <span class="t-num">{{ wordCount(drafts[activeTask]) }}</span> {{ t('writing.words-2') }}
            {{ saving ? t('writing.saving-2') : hasChanges ? t('writing.unsaved-changes') : t('writing.draft-saved') }}
          </p>
        </section>
      </div>
      <div v-if="confirming" class="dialog-overlay" @click.self="confirming = false" @keydown.esc="confirming = false">
        <div class="dialog card simulation-pane" role="dialog" aria-modal="true" aria-labelledby="simulation-submit-title">
          <h2 id="simulation-submit-title">{{ t('writing.submit-both-tasks') }}</h2>
          <p>{{ t('writing.both-tasks-will-be-saved-together-when') }}</p>
          <div class="simulation-tasks">
            <button type="button" class="btn btn-secondary" @click="confirming = false">{{ t('writing.continue-writing') }}</button>
            <button type="button" class="btn btn-primary" @click="confirmSubmission">{{ t('writing.confirm-submission') }}</button>
          </div>
        </div>
      </div>
    </template>

    <template v-else-if="session?.submittedAt">
      <div class="card simulation-pane">
        <h2>{{ t('writing.writing-submitted') }}</h2>
        <p v-if="session.submittedBy === 'timeout'" class="section-meta">{{ t('writing.time-is-up-both-drafts-were-submitted') }}</p>
        <p v-if="evaluationError" class="inline-message inline-message-error" role="alert">{{ evaluationError }}</p>
        <ul class="simulation-results">
          <li v-for="task in tasks" :key="task">
            <h3>{{ labels[task] }}</h3>
            <template v-if="session[task]">
              <p lang="en">{{ session[task].title }}</p>
              <p class="section-meta">{{ statusLabels[session[task].status] }} · {{ session[task].wordCount }} {{ t('writing.words') }}</p>
              <template v-if="session[task].wordCount > 0 && session[task].status !== 'unanswered'">
                <details>
                  <summary>{{ t('writing.view-submitted-draft') }}</summary>
                  <p class="simulation-text" lang="en">{{ session[task].contentText }}</p>
                </details>
                <button type="button" class="btn btn-secondary" :disabled="Boolean(evaluatingTask)"
                  :aria-label="labels[task] + ' ' + evaluationButton(session[task])" @click="openEvaluation(task)">
                  {{ evaluatingTask === task ? t('writing.opening') : evaluationButton(session[task]) }}
                </button>
              </template>
            </template>
            <p v-else class="section-meta">{{ t('writing.record-deleted') }}</p>
          </li>
        </ul>
      </div>
    </template>
  </div>
</template>

<style scoped>
.writing-simulation-page { display: grid; gap: var(--anth-space-5); max-width: 88rem; width: 100%; margin-inline: auto; }
.simulation-toolbar, .simulation-pane { padding: var(--anth-space-5); }
.simulation-toolbar, .simulation-tasks { display: flex; align-items: center; flex-wrap: wrap; gap: var(--anth-space-3); }
.simulation-toolbar { justify-content: space-between; }
.simulation-toolbar [aria-pressed="true"] { background: var(--anth-accent-soft); color: var(--anth-accent-ink); }
.simulation-pane { display: grid; align-content: start; gap: var(--anth-space-3); min-inline-size: 0; }
.simulation-workspace, .simulation-results { display: grid; grid-template-columns: repeat(auto-fit, minmax(min(21rem, 100%), 1fr)); gap: var(--anth-space-4); }
.simulation-text { white-space: pre-wrap; overflow-wrap: anywhere; }
.simulation-chart { object-fit: contain; max-width: 100%; max-height: 28rem; }
.simulation-textarea { inline-size: 100%; resize: vertical; }
.simulation-results { padding: 0; margin: 0; list-style: none; }
.simulation-results li { display: grid; align-content: start; gap: var(--anth-space-2); border: 1px solid var(--anth-rule); padding: var(--anth-space-3); min-inline-size: 0; }
.simulation-results li > button { justify-self: start; }
</style>
