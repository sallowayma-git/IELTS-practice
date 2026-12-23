import { t } from '../i18n/index.js'
import { invokeCommand, invokeData, invokeData as call, unwrapCommandResponse } from './tauri-bridge.js'
import { getSuite, cancelSuite, saveSuitePassageDraft } from './modes-repository.js'
import { archivedReading, isArchivedReading, listArchivedReading } from './archived-reading.js'

// Learner model
export async function getLearnerState(query = {}) {
  return await invokeData('learner_model_get_state', { query })
}

export async function getLearnerReviewNeeds(query = {}) {
  return await invokeData('learner_model_get_review_needs', { query })
}

// Desktop-only commands of the tablet (LAN) server. Each returns the full LanStatus.
export const getLanStatus = () => call('lan_status')
export const startLan = () => call('lan_start')
export const stopLan = () => call('lan_stop')
export const resolveLanPair = (requestId, approved) => call('lan_resolve_pair', { requestId, approved })
/** Take back control: revoke the tablet session, rotate the code, keep serving. */
export const disconnectLan = () => call('lan_disconnect')

// Practice library progress
export function getPracticeLibraryProgress(activity) {
  return call('practice_library_progress', { activity })
}

export function updatePracticeLibraryFlags(activity, assetId, patch) {
  return call('practice_library_update_flags', {
    cmd: { activity, assetId, isFavorite: patch.isFavorite, isManuallyDone: patch.isManuallyDone }
  })
}

// ZYZ reading import
export async function previewZyzReadingImport(payloadText) {
  const response = await invokeCommand('reading_preview_zyz_import', { cmd: { payloadText } })
  return unwrapCommandResponse(response, t('reading.preview-zyz-reading-records'))
}

export async function commitZyzReadingImport(payloadText, planId) {
  const response = await invokeCommand('reading_commit_zyz_import', { cmd: { payloadText, planId } })
  return unwrapCommandResponse(response, t('reading.import-zyz-reading-records'))
}

export { listArchivedReading }

// Writing feedback entries
export async function listWritingFeedbackEntries(attemptId) {
  return await invokeData('writing_feedback_entries_list', { attemptId }) || []
}

export function saveWritingFeedbackEntry(cmd) {
  return invokeData('writing_feedback_entry_save', { cmd })
}

export function deleteWritingFeedbackEntry(attemptId, entryId, expectedRevision) {
  return invokeData('writing_feedback_entry_delete', { attemptId, entryId, expectedRevision })
}

/**
 * Both answer `{ today, moods: { 'YYYY-MM-DD': { mood, chosen } } }`: the days
 * asked for that have a monster, and always today's.
 */
export async function getDayMoods(from, to) {
  return unwrapCommandResponse(await invokeCommand('day_moods', { from, to }), 'day moods')
}

/** `mood: null` hands the day back to the automatic rule. */
export async function setDayMood(day, mood) {
  return unwrapCommandResponse(await invokeCommand('day_mood_set', { day, mood }), 'day mood')
}

/**
 * Both answer `{ today, dailyGoal, items }`: finished reading and listening
 * passages, ordered by due date, each with its `review` state.
 */
export async function loadReviewQueue() {
  return unwrapCommandResponse(await invokeCommand('review_queue'), 'review queue')
}

/** `grade` is 0 to 3; `null` takes today's rating back. */
export async function rateReview(assetId, grade) {
  return unwrapCommandResponse(await invokeCommand('review_rate', { assetId, grade }), 'review rating')
}

const nativeSuites = {
  get: async suiteId => (await getSuite(suiteId)).session,
  save: async draft => (await saveSuitePassageDraft(draft)).result,
  review: suiteId => call('suite_get_review', { suiteId }),
  progress: (cmd, expectedUpdatedAt) => call('suite_save_progress', { cmd, expectedUpdatedAt }),
  submit: args => call('suite_submit', args)
}

function storage(id) {
  return isArchivedReading(id) ? archivedReading : nativeSuites
}

export const suiteWorkflow = {
  get: (id, options) => storage(id).get(id, options),
  save: (draft, suite) => storage(draft.suiteId).save(draft, suite),
  review: id => storage(id).review(id),
  progress: (cmd, version, suite) => storage(cmd.suiteId).progress(cmd, version, suite),
  submit: (args, suite) => storage(args.suiteId).submit(args, suite),
  cancel: async (suiteId, force, observed) => (await cancelSuite(suiteId, force, observed)).session,
  compare: suiteId => call('suite_compare', { suiteId }),
  restart: cmd => call('suite_restart', { cmd }),
  aiReview: suiteId => call('suite_get_ai_review', { suiteId }),
  runAiReview: suiteId => call('suite_run_ai_review', { suiteId }),
  owner: attemptId => call('reading_suite_owner', { attemptId }),
  prepare: (cmd, source, completedCopies) => call('suite_prepare', { cmd, source, completedCopies }),
  start: (cmd) => call('suite_start', { cmd }),
  submitAnswers(suite, draft) {
    const whole = (suite.workflow && suite.flowMode === 'simulation') || (suite.allowSubmitAll && draft.whole)
    return this.submit({
      suiteId: suite.sessionId, assetId: whole ? null : draft.assetId,
      expectedUpdatedAt: suite.updatedAt, revisions: whole ? undefined : draft.revisions
    }, suite)
  },
  active: () => call('suite_list_active')
}
