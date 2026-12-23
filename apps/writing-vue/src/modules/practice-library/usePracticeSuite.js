import { computed, ref } from 'vue'
import { t } from '../../i18n/index.js'
import { suiteWorkflow } from '../../api/commands.js'
import { announceRecoveredDraft, canOpenSuitePart, endSuite, isSuitePartSent, isSuiteSubmissionCommitted, suiteProgress } from './suiteLock.js'

const routes = { reading: 'PracticeReading', listening: 'PracticeListening' }

function reviewPart(id, index, question) {
  return { name: 'PracticeReadingSuiteReview', params: { sessionId: id },
    query: { suiteSessionId: id, part: String(index), question } }
}

export async function suiteReviewLocation(attemptId, knownSuiteId, question) {
  const id = knownSuiteId || await suiteWorkflow.owner(attemptId)
  if (!id) return null
  const session = await suiteWorkflow.get(id)
  const index = session.sequence.findIndex(item => item.attemptId === attemptId && item.status === 'submitted')
  return index < 0 ? null : reviewPart(id, index, question)
}

// One session owns the current part, its draft version and receipt state. The
// subject supplies only the route, current asset, timer snapshot and position.
export function usePracticeSuite({ activity, suiteId, assetId, session = ref(null), readTimer }, workflow = suiteWorkflow) {
  const sequence = computed(() => session.value?.sequence || [])
  const passages = computed(() => session.value?.workflow?.passages || [])
  const index = computed(() => sequence.value.findIndex(item => item.assetId === assetId()))
  const entry = computed(() => sequence.value[index.value] || null)
  const passage = computed(() => passages.value[index.value] || null)
  const active = computed(() => session.value?.status === 'active')
  const simulation = computed(() => session.value?.flowMode === 'simulation')
  const partSubmitted = computed(() => entry.value?.status === 'submitted')
  const awaitingStatus = ref(false)
  const outdated = ref(false)
  const sentLocked = computed(() => awaitingStatus.value || isSuitePartSent(session.value, assetId()))
  const canOpen = target => !outdated.value && !awaitingStatus.value && canOpenSuitePart(session.value, target)

  async function load() {
    const id = suiteId()
    const asset = assetId()
    const loaded = await workflow.get(id, { assetId: asset })
    if (id !== suiteId() || asset !== assetId() || (loaded?.activity || 'reading') !== activity ||
        !loaded?.sequence.some(item => item.assetId === assetId())) {
      throw new Error(t('reading.this-passage-does-not-belong-to'))
    }
    session.value = loaded
    awaitingStatus.value = false
    outdated.value = false
  }

  function location(target, questionId) {
    const item = sequence.value[target]
    const query = { suiteSessionId: suiteId(), question: questionId || undefined }
    const name = routes[activity]
    const params = { assetId: item.assetId }
    if (item.status !== 'submitted') return { name, params, query }
    if (activity === 'reading') return reviewPart(suiteId(), target, questionId)
    return { name: name + 'Review', params: { ...params, attemptId: item.attemptId }, query }
  }

  const completedRoute = () => ({ name: 'PracticeReadingSuiteReview',
    params: { sessionId: suiteId() }, query: { suiteSessionId: suiteId() } })

  function afterSubmit() {
    if (session.value.status === 'completed') return completedRoute()
    if (session.value.flowMode === 'stationary') return location(index.value)
    if (!sequence.value[session.value.currentIndex]) {
      return { name: 'PracticeReadingSuite', params: { sessionId: suiteId() } }
    }
    const next = location(session.value.currentIndex)
    next.query.suiteContinue = '1'
    return next
  }

  // Compare the version inside the same host transaction as the write. If
  // another client has advanced the set, never autosave this stale screen again.
  async function update(write) {
    if (outdated.value) throw new Error(t('reading.suite-changed-reopen'))
    try {
      return await write(session.value.updatedAt)
    } catch (failure) {
      if (failure?.kind === 'conflict' || failure?.kind === 'outcome_unknown') {
        outdated.value = true
        throw new Error(t('reading.suite-changed-reopen'))
      }
      throw failure
    }
  }

  async function save(draft) {
    const result = await update(expectedUpdatedAt => workflow.save({
      ...draft, suiteId: suiteId(), timerSnapshot: readTimer(), expectedUpdatedAt
    }, session.value))
    session.value = result.suiteSession
    return result.attempt
  }

  async function moveTo(target, position) {
    const progress = suiteProgress(session.value, assetId(), target, position, readTimer)
    session.value = await update(version => workflow.progress(progress, version, session.value))
  }

  async function switchPart(target, questionId, position, resume) {
    if (!canOpen(target)) return null
    const route = location(target, questionId)
    if (sequence.value[target].status !== 'submitted') {
      if (session.value.workflow) await moveTo(target, position)
      if (resume) route.query.suiteContinue = '1'
    }
    return route
  }

  // A missing reply is not proof that the submission failed. Do not let a
  // retry overwrite the saved draft before checking for a receipt.
  async function refreshSubmission(whole = false) {
    const previous = session.value
    await load()
    return reconcileVersion(previous, whole)
  }

  function reconcileVersion(previous, whole = false) {
    if (whole ? session.value.status === 'completed' : isSuiteSubmissionCommitted(session.value, assetId())) return true
    if (active.value && session.value.updatedAt !== previous.updatedAt && !sentLocked.value) {
      outdated.value = true
      throw new Error(t('reading.suite-changed-reopen'))
    }
    return false
  }

  async function grade(revisions, whole = false) {
    if (outdated.value) throw new Error(t('reading.suite-changed-reopen'))
    if (awaitingStatus.value && await refreshSubmission(whole)) return null
    if (!active.value) throw new Error(t('listening.suite-ended'))
    const previous = session.value
    let result
    try {
      result = await workflow.submitAnswers(previous, { assetId: assetId(), revisions, whole })
    } catch (failure) {
      awaitingStatus.value = true
      if (await refreshSubmission(whole).catch(() => false)) return null
      if (outdated.value) throw new Error(t('reading.suite-changed-reopen'))
      throw failure
    }
    session.value = result.suite
    // An explicit multi-part submission can advance the version before failing.
    if (result.failed && !whole) reconcileVersion(previous)
    announceRecoveredDraft(result)
    return result.failed || null
  }

  async function end(confirm) {
    if (outdated.value) throw new Error(t('reading.suite-changed-reopen'))
    if (awaitingStatus.value) await refreshSubmission()
    if (!active.value) return session.value
    try {
      const ended = await endSuite(session.value, { confirm, cancel: workflow.cancel })
      if (ended) session.value = ended
      return ended
    } catch (failure) {
      // Never replace the version beneath unsaved answers on a failed close.
      awaitingStatus.value = true
      await refreshSubmission().catch(() => {})
      if (!active.value) return session.value
      throw failure
    }
  }

  return { session, sequence, passages, index, entry, passage, active, simulation, partSubmitted,
    sentLocked, awaitingStatus, outdated, load, canOpen, location, completedRoute, afterSubmit, save, moveTo, switchPart, grade, end }
}
