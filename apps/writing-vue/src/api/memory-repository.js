import { invokeData } from './tauri-bridge.js'

/**
 * Memory Center repository — Tauri command bridge.
 *
 * Thin wrappers over invokeData.
 * No special cases, no per-command branching. Each export is one capability
 * already registered in src-tauri/src/lib.rs invoke_handler.
 */

// --- M3 memory core ---

export async function getMemoryContextPreview(query = {}) {
  return await invokeData('memory_context_preview', { input: query })
}

// Notebook reads the governable catalog with metadata and evidence IDs.
export async function getMemoryCatalog(query = {}) {
  return await invokeData('memory_catalog_list', {
    input: {
      includeArchived: query?.includeArchived ?? false,
      limit: query?.limit ?? 100,
      offset: query?.offset ?? 0
    }
  })
}

export async function putExplicitPreference(command) {
  return await invokeData('memory_put_explicit_preference', { input: command })
}

// The learner's own active preferences (Notebook "你告诉我们的").
export async function listExplicitPreferences() {
  return await invokeData('memory_list_explicit_preferences', {})
}

export async function deleteExplicitPreference(command) {
  return await invokeData('memory_delete_explicit_preference', { input: command })
}

export async function forgetMemory(command) {
  return await invokeData('memory_forget', { input: command })
}

// --- M6 + M8 feedback ---

// Mirrors crates/ielts-domain/src/coach_feedback.rs `CoachFeedbackKind`
// (serde snake_case). Pinned by developer/tests/js/coachFeedbackContract.test.mjs.
export const COACH_FEEDBACK_KINDS = Object.freeze([
  'thumbs_up',
  'thumbs_down',
  'too_long',
  'too_short',
  'too_abstract',
  'need_example',
  'need_step_by_step',
  'incorrect',
  'not_relevant',
  'reask_same_question',
  'style_correction'
])

function requireText(value, field) {
  const text = String(value ?? '').trim()
  if (!text) {
    const error = new Error(`${field} is required`)
    error.code = 'coach_feedback.invalid_command'
    throw error
  }
  return text
}

/**
 * M6-05 coach_record_feedback. Command shape mirrors RecordCoachFeedbackCommand
 * (deny_unknown_fields): userId, coachMessageId, feedbackKind, payload?.
 * The backend is idempotent on (coachMessageId, feedbackKind) and keeps one
 * verdict (thumbs_up / thumbs_down / incorrect) per message: a different
 * verdict returns the one already stored.
 */
export async function recordCoachFeedback(coachMessageId, feedbackKind, payload = undefined) {
  if (!COACH_FEEDBACK_KINDS.includes(feedbackKind)) {
    const error = new Error(`unknown coach feedback kind: ${feedbackKind}`)
    error.code = 'coach_feedback.invalid_command'
    throw error
  }
  const command = {
    userId: 'local',
    coachMessageId: requireText(coachMessageId, 'coachMessageId'),
    feedbackKind
  }
  if (payload !== undefined && payload !== null) command.payload = payload
  return await invokeData('coach_record_feedback', { command })
}

/**
 * M6-06 coach_record_reask_link. Command shape mirrors RecordReaskLinkCommand
 * (deny_unknown_fields): userId, parentAssistantMessageId, newUserMessageId.
 * Only for an explicit re-ask of the parent answer — a new question is not a re-ask.
 */
export async function recordCoachReaskLink(parentAssistantMessageId, newUserMessageId) {
  const command = {
    userId: 'local',
    parentAssistantMessageId: requireText(parentAssistantMessageId, 'parentAssistantMessageId'),
    newUserMessageId: requireText(newUserMessageId, 'newUserMessageId')
  }
  return await invokeData('coach_record_reask_link', { command })
}

/**
 * Durable feedback recorded in a coach thread (oldest first), used to restore
 * the one-verdict-per-answer lock when a past attempt is reopened.
 */
export async function listCoachFeedback(threadId) {
  const records = await invokeData('coach_list_feedback', {
    threadId: requireText(threadId, 'threadId')
  })
  return Array.isArray(records) ? records : []
}

/**
 * Coach preference card. Unlike the commands above these take direct arguments
 * (no `input`/`command` wrapper). The host owns the rules: confirm writes the
 * learner's (possibly edited) text as one long-term preference and is idempotent
 * per (messageId, noteIndex); dismiss only records the decision.
 * Errors carry `memory_card.*` codes (see memory-repository.d.ts).
 */
export async function confirmCoachMemoryCard(messageId, noteIndex, text) {
  return await invokeData('coach_confirm_memory_card', {
    messageId: requireText(messageId, 'messageId'),
    noteIndex,
    text: String(text ?? '')
  })
}

export async function dismissCoachMemoryCard(messageId, noteIndex) {
  return await invokeData('coach_dismiss_memory_card', {
    messageId: requireText(messageId, 'messageId'),
    noteIndex
  })
}

export async function recordMemoryFeedback(memoryId, feedbackKind, correction = undefined) {
  return await invokeData('memory_record_feedback', {
    memoryId,
    feedbackKind,
    ...(correction ? { correction } : {})
  })
}

export async function notebookPreferenceQueue(action) {
  const command = 'coach_notebook_preference_queue'
  return await invokeData(command, { action })
}

// --- M7 journal / dream ---

export async function triggerDailyDream(query) {
  return await invokeData('dream_run_daily', { query })
}

// Round-3 audit (A3): `triggerWeeklyDream` was removed. The `dream_run_weekly`
// Tauri command is no longer registered, because weekly consolidation writes
// active memory and supersedes supports — the webview must never be the source
// of those patterns. Weekly consolidation now runs host-internally, driven by
// the Python sidecar over the host-gated reverse RPC.

export async function getDailyJournal(query) {
  return await invokeData('journal_get_daily', { query })
}

export async function getBackgroundJobStatus() {
  return await invokeData('background_job_status', {})
}

export async function getWeeklyReports(limit = 8, offset = 0) {
  return await invokeData('weekly_report_list', { limit, offset })
}

// The host caps a page at 52 rows. Read the archive to its end before numbering
// the notebook, so older months remain reachable and new weeks keep old numbers.
async function readWeeklyArchive(readPage) {
  const limit = 52
  const rows = []
  while (true) {
    const page = await readPage(limit, rows.length)
    rows.push(...page)
    if (page.length < limit) return rows
  }
}

export async function getAllWeeklyReports() {
  return readWeeklyArchive(getWeeklyReports)
}

/** This week's report so far (state "live"), or null when nothing was practised since the last finished week. */
export async function getCurrentWeeklyReport() {
  return await invokeData('weekly_report_current', {})
}

export const memoryRepository = {
  getMemoryContextPreview,
  putExplicitPreference,
  listExplicitPreferences,
  deleteExplicitPreference,
  forgetMemory,
  recordCoachFeedback,
  recordCoachReaskLink,
  listCoachFeedback,
  confirmCoachMemoryCard,
  dismissCoachMemoryCard,
  recordMemoryFeedback,
  triggerDailyDream,
  getDailyJournal,
  getBackgroundJobStatus,
  getWeeklyReports,
  getAllWeeklyReports,
  getCurrentWeeklyReport
}

export default memoryRepository
