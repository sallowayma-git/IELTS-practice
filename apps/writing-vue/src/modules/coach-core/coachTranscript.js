// Pure transcript and memory-card logic shared by every coach surface (Nina,
// reading/listening coach, writing coach). No Vue, no host calls.

/** @typedef {Record<string, any>} AnyRecord */

/**
 * @typedef {object} CoachTranscriptEntry
 * @property {string} id
 * @property {'assistant' | 'user'} role
 * @property {string} status
 * @property {string} content
 * @property {boolean} isError
 * @property {boolean} persisted True only for user/assistant rows read back from coach_list_messages (real coach message ids).
 * @property {unknown[]} followUps
 * @property {AnyRecord | null} snapshot
 */

/**
 * What this view knows of a card besides the host's `memoryCardState`.
 * @typedef {{ status: 'saving' | 'confirmed' | 'dismissed' | 'failed', text?: string, error?: string }} MemoryCardLocal
 */

/**
 * One card as a panel draws it. Dismissed and superseded cards have no view.
 * @typedef {object} CoachMemoryCardView
 * @property {string} messageId
 * @property {number} noteIndex
 * @property {string} text The coach's suggested wording, the box's initial value.
 * @property {'pending' | 'confirmed'} state
 * @property {string} savedText The wording just saved; empty when the card was confirmed in an earlier visit.
 * @property {boolean} busy A request is in flight (any card): no second one may start.
 * @property {string} error
 */

export const MEMORY_CARD_TEXT_LIMIT = 300

// What a preference card does in the learner's words, per host error code.
const MEMORY_CARD_NOT_FOUND = '找不到这条对话，请刷新后再试'
const MEMORY_CARD_RETRY = '保存失败，请重试'
export const MEMORY_CARD_ERRORS = {
  'memory_card.invalid_text': '这条偏好为空、太长或包含不能保存的内容，请修改后再试',
  'memory_card.rejected': '这条偏好已经记过，或与已有设置冲突',
  'memory_card.no_source': MEMORY_CARD_NOT_FOUND,
  'memory_card.not_found': MEMORY_CARD_NOT_FOUND,
  'memory_card.persistence_failed': MEMORY_CARD_RETRY
}

/** @returns {AnyRecord | null} */
export function asRecord(value) {
  return value && typeof value === 'object' ? value : null
}

/** @returns {string} */
export function errorField(error, key) {
  const record = asRecord(error)
  return record ? String(record[key] || '').trim() : ''
}

function normalizeRow(entry, index) {
  const row = asRecord(entry)
  if (!row) return null
  const snapshot = asRecord(row.snapshot) || asRecord(row.structuredPayload)
  const content = String(row.content || snapshot?.answer || snapshot?.message || '').trim()
  if (!content) return null
  const status = String(row.status || '').toLowerCase()
  return {
    id: String(row.id || row.createdAt || `coach_${index}`),
    role: row.role === 'assistant' || row.role === 'system' ? 'assistant' : 'user',
    status: String(row.status || (row.role === 'assistant' ? 'completed' : '')).toLowerCase(),
    content,
    isError: Boolean(row.isError || status === 'failed'),
    // System rows render as assistant bubbles but are not assistant messages.
    persisted: Boolean(row.id) && row.role !== 'system',
    followUps: Array.isArray(row.followUps)
      ? row.followUps
      : (Array.isArray(snapshot?.followUps) ? snapshot.followUps : []),
    snapshot
  }
}

/** @returns {CoachTranscriptEntry[]} */
export function normalizeCoachTranscript(value, limit = 40) {
  return (Array.isArray(value) ? value : [])
    .map(normalizeRow)
    .filter(Boolean)
    .slice(-limit)
}

/** @param {CoachTranscriptEntry | null | undefined} entry */
export function isFeedbackEligible(entry) {
  return Boolean(
    entry
    && entry.persisted
    && entry.role === 'assistant'
    && entry.status === 'completed'
    && !entry.isError
  )
}

/** @param {CoachTranscriptEntry} entry */
function memoryCardOf(entry) {
  const card = asRecord(entry.snapshot?.memoryCard)
  const text = typeof card?.text === 'string' ? card.text.trim() : ''
  const noteIndex = card?.noteIndex
  if (!isFeedbackEligible(entry) || !text) return null
  return Number.isInteger(noteIndex) && noteIndex >= 0 ? { noteIndex, text } : null
}

// What the learner did with a card: the host's word first (it survives reloads),
// then what this view just did.
/** @param {CoachTranscriptEntry} entry @param {MemoryCardLocal | undefined} local */
function memoryCardDecision(entry, local) {
  const saved = entry.snapshot?.memoryCardState
  if (saved === 'confirmed' || saved === 'dismissed') return saved
  return local?.status === 'confirmed' || local?.status === 'dismissed' ? local.status : ''
}

/**
 * Which preference cards the panel shows, by message id. A decided card is
 * settled: confirmed stays as a one-line receipt, dismissed disappears. Only the
 * newest card in the thread can still ask; a newer card supersedes every older
 * undecided one for good (even once the newer one is dismissed), so the
 * conversation never fills with questions or revives a stale one.
 * @param {CoachTranscriptEntry[]} transcript
 * @param {Record<string, MemoryCardLocal>} local
 * @returns {Record<string, CoachMemoryCardView>}
 */
export function memoryCardViews(transcript, local) {
  const busy = Object.values(local).some((item) => item.status === 'saving')
  const views = []
  let newestId = ''
  for (const entry of transcript) {
    const card = memoryCardOf(entry)
    if (!card) continue
    newestId = entry.id
    const decision = memoryCardDecision(entry, local[entry.id])
    if (decision === 'dismissed') continue
    views.push({
      messageId: entry.id,
      ...card,
      state: decision === 'confirmed' ? 'confirmed' : 'pending',
      savedText: decision === 'confirmed' ? (local[entry.id]?.text || '') : '',
      busy,
      error: local[entry.id]?.status === 'failed' ? (local[entry.id].error || '') : ''
    })
  }
  return Object.fromEntries(
    views.filter((view) => view.state === 'confirmed' || view.messageId === newestId).map((view) => [view.messageId, view])
  )
}

/** @returns {MemoryCardLocal} */
export function memoryCardFailure(failure) {
  const code = errorField(failure, 'code')
  // Dismiss lost a race with a confirm: the card is settled, show it so.
  if (code === 'memory_card.already_confirmed') return { status: 'confirmed' }
  return { status: 'failed', error: MEMORY_CARD_ERRORS[code] || MEMORY_CARD_RETRY }
}
