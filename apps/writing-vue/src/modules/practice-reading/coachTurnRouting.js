/**
 * How one coach turn relates to the conversation before it.
 *
 * Task instructions are ephemeral: a quick action's hidden template is used for
 * one model call and never replayed. What the model still sees of earlier turns
 * is decided here, once, from the turn alone:
 *
 *   isolated  the host sends no earlier history for this call
 *   compact   the template shrinks to "same way as last time" (history is kept,
 *             so the model can see the shape of its previous answer)
 *
 * Pure functions, no Vue: the composable and the tests share them.
 */

/** A repeat of the same structured action counts as "same way" for this long. */
export const COMPACT_WINDOW_MS = 30 * 60 * 1000

/** Quick and selection actions: one self-contained request, answered in a set shape. */
export const STRUCTURED_ACTIONS = Object.freeze([
  'hint',
  'explain',
  'similar',
  'recommend_drills',
  'explain_selection',
  'locate_evidence',
  'find_paraphrases',
  'sentence_analysis'
])

// The learner is talking, not pressing a button: whatever was said before stays in play.
/**
 * The host sends only a bounded tail of the thread as history. A structured turn
 * older than this many rows is no longer in what the model sees, so "same way as
 * last time" would point at a reply it cannot read.
 */
export const HISTORY_WINDOW_ROWS = 12

const CONTINUING_PROMPT_KINDS = Object.freeze(['freeform', 'followup', 'reask'])

const CONTINUE = Object.freeze({ isolated: false, compact: false })
const COMPACT = Object.freeze({ isolated: false, compact: true })
const ISOLATED = Object.freeze({ isolated: true, compact: false })

export function isStructuredAction(action) {
  return STRUCTURED_ACTIONS.includes(String(action || ''))
}

/**
 * `turn` is `{ action, promptKind, targetText }`; `last` is the previous
 * structured turn `{ action, targetText, at, completed }` or null. First match wins.
 */
export function routeCoachTurn(turn, last, now = Date.now()) {
  const promptKind = String(turn?.promptKind || 'freeform')
  if (CONTINUING_PROMPT_KINDS.includes(promptKind)) return CONTINUE
  // `review_set` and any action this table does not know keep today's behaviour.
  if (!isStructuredAction(turn?.action)) return ISOLATED
  const age = now - Number(last?.at)
  const sameWay = Boolean(last)
    && last.action === turn.action
    && last.completed === true
    && age >= 0
    && age <= COMPACT_WINDOW_MS
  return sameWay ? COMPACT : ISOLATED
}

/**
 * The last structured turn of a stored thread, read back from the host's rows
 * (user rows carry the request's `action` in `structuredPayload`). It counts as
 * completed when a later assistant row finished. Null when there is none within
 * the last HISTORY_WINDOW_ROWS rows or its time is unknown.
 */
export function lastStructuredTurnFromRows(rows) {
  const list = Array.isArray(rows) ? rows : []
  const oldest = Math.max(0, list.length - HISTORY_WINDOW_ROWS)
  for (let index = list.length - 1; index >= oldest; index -= 1) {
    const row = list[index]
    const action = String((row?.structuredPayload || row?.snapshot || {}).action || '')
    if (row?.role !== 'user' || !isStructuredAction(action)) continue
    const at = Date.parse(row.createdAt)
    if (Number.isNaN(at)) return null
    // Only the replies to this very message count: stop at the next user row.
    const next = list.findIndex((later, at) => at > index && later?.role === 'user')
    const replies = list.slice(index + 1, next === -1 ? undefined : next)
    const completed = replies.some((reply) => (
      reply?.role === 'assistant' && String(reply.status || 'completed').toLowerCase() === 'completed'
    ))
    return { action, targetText: '', at, completed }
  }
  return null
}
