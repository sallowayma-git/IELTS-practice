// Answers are queued inside the round snapshot and sent in order. A failed send stays queued.

// The backend will never accept these; retrying them would block every later answer.
export const UNSENDABLE_CODES = new Set(['vocab.dictation_item_missing', 'vocab.dictation_invalid_spelling'])
export const ANSWER_MAX_CHARS = 120
export const MAX_REJECTIONS = 5

/** choice: the chosen option's term, or null for "不知道". */
export function buildAnswerCommand({ round, itemId, practiceMode, correct, typed = '', requestId, answeredAt }) {
  const spelling = String(typed).trim().slice(0, ANSWER_MAX_CHARS)
  const skipped = correct === null || !spelling
  return {
    requestId, itemId, sessionId: round.sessionId, practiceMode, skipped, answeredAt,
    ...(round.listId ? { listId: round.listId } : {}),
    ...(skipped ? {} : { spellingAnswer: spelling })
  }
}

/**
 * Send queued answers oldest first. read() -> first command or undefined, ack(requestId) removes it.
 * Resolves { failure } with the first transport error, which leaves the rest queued.
 */
export async function flushOutbox({ read, ack, send, deadLetter, failures = new Map(), alive = () => true }) {
  for (let command = read(); command && alive(); command = read()) {
    try {
      await send(command)
    } catch (failure) {
      if (!UNSENDABLE_CODES.has(failure?.code)) {
        if (!rejectedForGood(command, failure, failures)) return { failure }
        deadLetter(command.requestId)
        continue
      }
    }
    ack(command.requestId)
  }
  return { failure: null }
}

/** A coded (non-transport) rejection that keeps repeating is dead-lettered; transport errors retry forever. */
function rejectedForGood(command, failure, failures) {
  if (!failure?.code) return false
  const count = (failures.get(command.requestId) || 0) + 1
  failures.set(command.requestId, count)
  return count >= MAX_REJECTIONS
}
