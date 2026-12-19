// The round snapshot owns the commands. Backoff is local to this panel, not part of the payload.

// Only these explicit input rejections require a manual retry.
export const UNSENDABLE_CODES = new Set([
  'vocab.dictation_item_missing', 'vocab.dictation_invalid_spelling', 'vocab.dictation_invalid_answer'
])
export const ANSWER_MAX_CHARS = 120
const FIRST_RETRY_MS = 5000
const MAX_RETRY_MS = 60000

/** Choices carry the option identity for grading and its text for history. */
export function buildAnswerCommand({ round, itemId, practiceMode, correct, typed = '', selectedItemId, requestId, answeredAt }) {
  const spelling = String(typed).trim().slice(0, ANSWER_MAX_CHARS)
  const selected = (practiceMode === 'word_choice' || practiceMode === 'listen_choice') && selectedItemId
  const skipped = correct === null || (!spelling && !selected)
  return {
    requestId, itemId, sessionId: round.sessionId, practiceMode, skipped, answeredAt,
    ...(round.listId ? { listId: round.listId } : {}),
    ...(!skipped && selected ? { selectedItemId } : {}),
    ...(!skipped && spelling ? { spellingAnswer: spelling } : {})
  }
}

export function retryDelay(retries, now = Date.now()) {
  let delay = MAX_RETRY_MS
  for (const { retryAt } of retries.values()) delay = Math.min(delay, retryAt - now)
  return Math.max(0, delay)
}

/** read(eligible) returns the oldest eligible command. Preserve order for each word
 * so a delayed miss still schedules it first, without holding up unrelated words. */
export async function flushOutbox({ read, ack, send, deadLetter, retries = new Map(), alive = () => true, now = Date.now }) {
  const blocked = new Set()
  const eligible = command => !blocked.has(command.itemId)
  let failure = null
  for (let command = read(eligible); command && alive() && eligible(command); command = read(eligible)) {
    const { requestId, itemId } = command
    const retry = retries.get(requestId)
    if (retry?.retryAt > now()) {
      blocked.add(itemId)
      continue
    }
    try {
      await send(command)
    } catch (error) {
      if (!alive()) break
      if (deadLetter && UNSENDABLE_CODES.has(error?.code)) {
        retries.delete(requestId)
        deadLetter(requestId, error.code)
        continue
      }
      const delay = retry ? Math.min(MAX_RETRY_MS, retry.delay * 2) : FIRST_RETRY_MS
      retries.set(requestId, { retryAt: now() + delay, delay })
      blocked.add(itemId)
      failure ??= error
      continue
    }
    if (!alive()) break
    retries.delete(requestId)
    ack(requestId)
  }
  return { failure }
}
