import { t, formatUiError } from '../../i18n/index.js'
import { computed, onBeforeUnmount, onMounted, reactive, ref, shallowRef, watch } from 'vue'
import {
  getWritingSimulation,
  saveWritingSimulationDraft,
  submitWritingSimulation
} from '@/api/writing-simulation-repository.js'
import { WRITING_SIMULATION_TASKS as tasks } from './writingSimulationRoutes.js'

const REVISION_CONFLICT = 'writing.simulation_revision_conflict'
const DRAFT_SAVE_DELAY_MS = 300
const FINAL_SAVE_WINDOW_MS = 1000

export function useWritingSimulation(readId) {
  const session = shallowRef(null)
  const drafts = reactive({ task1: '', task2: '' })
  const baselines = reactive({ task1: null, task2: null })
  const remainingMs = ref(0)
  const loading = ref(true)
  const refreshing = ref(false)
  const saving = ref(false)
  const submitting = ref(false)
  const loadError = ref('')
  const writeError = ref('')
  const canEdit = computed(() => Boolean(session.value && !session.value.submittedAt && remainingMs.value > 0 && !submitting.value))
  const isDirty = (task) => Boolean(baselines[task] && drafts[task] !== baselines[task].contentText)
  const hasChanges = computed(() => tasks.some(isDirty))
  const hasConflict = (task) => isDirty(task) && session.value?.[task]?.revision !== baselines[task]?.revision
  const conflicts = computed(() => tasks.filter(hasConflict))
  const canSubmit = computed(() => canEdit.value && !conflicts.value.length)
  const canSave = (task) => isDirty(task) && !hasConflict(task)
  let tail = Promise.resolve()
  let generation = 0
  let alive = true
  let saveTimer
  let clockTimer
  let sampledAt = 0
  let sampledRemaining = 0
  let timeoutChecked = false

  function enqueue(action) {
    const requestedId = readId()
    const requestedGeneration = generation
    const current = () => alive && requestedGeneration === generation && requestedId === readId()
    // Serialize saves, refreshes and submission so final drafts use acknowledged revisions.
    const queued = tail.then(() => current() ? action(requestedId, current) : false)
    tail = queued.catch(() => {})
    return queued
  }

  function adoptBaseline(task, slot, keepDraft = false) {
    baselines[task] = slot ? { revision: slot.revision, contentText: slot.contentText } : null
    if (!keepDraft) drafts[task] = slot?.contentText || ''
  }

  function accept(next, acknowledgedTask = null) {
    const previous = session.value
    const replace = !previous || Boolean(next.submittedAt)
    for (const task of tasks) {
      const slot = next[task]
      const savedSlot = previous?.[task]
      if (previous?.id === next.id && slot && savedSlot?.attemptId === slot.attemptId &&
          !Object.hasOwn(slot, 'chartImage')) {
        next[task] = { ...slot, chartImage: savedSlot.chartImage }
      }
      if (replace || !slot) adoptBaseline(task, slot)
      else if (task === acknowledgedTask) adoptBaseline(task, slot, true)
      else if (!isDirty(task)) adoptBaseline(task, slot)
    }
    session.value = next
    sampledAt = performance.now()
    sampledRemaining = next.submittedAt ? 0 : Math.max(0, Date.parse(next.deadlineAt) - Date.parse(next.serverNow))
    remainingMs.value = sampledRemaining
    if (sampledRemaining > 0) timeoutChecked = false
    if (next.submittedAt) {
      clearSaveTimer()
      writeError.value = ''
    }
  }

  async function refresh() {
    if (refreshing.value) return false
    refreshing.value = true
    return enqueue(async (id, current) => {
      try {
        const next = await getWritingSimulation(id)
        if (current()) {
          accept(next)
          loadError.value = ''
        }
        return true
      } catch (failure) {
        if (current()) loadError.value = formatUiError(failure, 'writing.could-not-load-the-simulation-status')
        return false
      } finally {
        if (current()) {
          refreshing.value = false
          loading.value = false
        }
      }
    })
  }

  function tick() {
    if (!session.value || session.value.submittedAt) return
    remainingMs.value = Math.max(0, sampledRemaining - (performance.now() - sampledAt))
    if (remainingMs.value === 0 && !timeoutChecked) {
      timeoutChecked = true
      clearSaveTimer()
      void refresh()
    }
  }

  function scheduleSave() {
    if (saveTimer == null && canEdit.value && tasks.some(canSave)) {
      const timeLeft = sampledRemaining - (performance.now() - sampledAt)
      const delay = timeLeft > FINAL_SAVE_WINDOW_MS ? DRAFT_SAVE_DELAY_MS : 0
      saveTimer = setTimeout(() => { void flushDrafts() }, delay)
    }
  }

  function clearSaveTimer() {
    clearTimeout(saveTimer)
    saveTimer = undefined
  }

  async function reconcileConflict(id, current, failure, action) {
    if (failure?.code !== REVISION_CONFLICT) {
      writeError.value = formatUiError(failure, 'writing.the-draft-was-not-saved-try-again')
      return
    }
    try {
      const next = await getWritingSimulation(id)
      if (!current()) return
      accept(next)
      if (!next.submittedAt && !conflicts.value.length && action === 'submit') {
        writeError.value = t('writing.the-saved-drafts-were-refreshed-review-them')
      }
      if (action === 'save') scheduleSave()
    } catch (err) {
      if (current()) writeError.value = formatUiError(err, 'writing.could-not-check-the-saved-draft-try')
    }
  }

  function flushDrafts() {
    clearSaveTimer()
    return enqueue(async (id, current) => {
      if (!canEdit.value || !tasks.some(canSave)) return !hasChanges.value
      saving.value = true
      writeError.value = ''
      try {
        for (const taskType of tasks) {
          if (!canEdit.value || !canSave(taskType)) continue
          const next = await saveWritingSimulationDraft({
            simulationId: id, taskType,
            expectedRevision: baselines[taskType].revision, contentText: drafts[taskType]
          })
          if (!current()) return false
          accept(next, taskType)
        }
        scheduleSave()
        return !hasChanges.value
      } catch (failure) {
        if (current()) await reconcileConflict(id, current, failure, 'save')
        return false
      } finally {
        if (current()) saving.value = false
      }
    })
  }

  function editDraft(task, contentText) {
    if (!canEdit.value) return
    drafts[task] = contentText
    if (!isDirty(task)) adoptBaseline(task, session.value[task])
    scheduleSave()
  }

  function resolveConflict(task, keepDraft) {
    if (!canEdit.value || !hasConflict(task)) return
    adoptBaseline(task, session.value[task], keepDraft)
    scheduleSave()
  }

  function finish() {
    if (!canSubmit.value) return
    submitting.value = true
    clearSaveTimer()
    return enqueue(async (id, current) => {
      writeError.value = ''
      try {
        if (session.value.submittedAt) return
        if (remainingMs.value === 0) {
          const next = await getWritingSimulation(id)
          if (current()) accept(next)
          return
        }
        if (conflicts.value.length) return
        const finalDrafts = Object.fromEntries(tasks.map(task => [task, {
          expectedRevision: baselines[task].revision, contentText: drafts[task]
        }]))
        const next = await submitWritingSimulation({ simulationId: id, finalDrafts })
        if (current()) accept(next)
      } catch (failure) {
        if (current()) await reconcileConflict(id, current, failure, 'submit')
      } finally {
        if (current()) submitting.value = false
      }
    })
  }

  async function canLeave() {
    // An in-flight save can change the baseline even if the editor currently matches it.
    await tail
    if (!session.value || session.value.submittedAt || !hasChanges.value) return true
    if (remainingMs.value === 0) {
      if (refreshing.value) await tail
      else await refresh()
      return Boolean(session.value?.submittedAt)
    }
    return flushDrafts()
  }

  function onFocus() {
    if (document.visibilityState === 'visible') void refresh()
  }

  watch(readId, () => {
    generation += 1
    tail = Promise.resolve()
    clearSaveTimer()
    session.value = null
    for (const task of tasks) adoptBaseline(task, null)
    loading.value = true
    refreshing.value = false
    saving.value = false
    submitting.value = false
    timeoutChecked = false
    loadError.value = ''
    writeError.value = ''
    void refresh()
  }, { immediate: true })

  onMounted(() => {
    clockTimer = setInterval(tick, 250)
    document.addEventListener('visibilitychange', onFocus)
    window.addEventListener('focus', onFocus)
  })
  onBeforeUnmount(() => {
    alive = false
    clearSaveTimer()
    clearInterval(clockTimer)
    document.removeEventListener('visibilitychange', onFocus)
    window.removeEventListener('focus', onFocus)
  })

  return {
    session, drafts, remainingMs, loading, refreshing, saving, submitting, canEdit,
    canSubmit, loadError, writeError, hasChanges, conflicts, refresh, editDraft, resolveConflict,
    flushDrafts, finish, canLeave
  }
}
