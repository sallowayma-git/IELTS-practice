// One round = a queue of copies of words plus what has been answered.
// round = { version, sessionId, listId, poolLabel, pool, loop, batch, queue:[{itemId,copy}], index,
//           cleared:Set, history:[{itemId,correct,typed,copy}], streak, outbox:[command] }
// Rounds are immutable: every function returns a new round.

import { shuffled } from './choiceOptions.js'
import { UNSENDABLE_CODES } from './answerOutbox.js'

export const DICTATION_SNAPSHOT_KEY = 'vocabulary-dictation-session'
export const ROUND_VERSION = 2
export const LOOP_OFFSETS = Object.freeze([4, 10])

const idsOf = items => [...new Set(items.map(item => item?.id).filter(id => typeof id === 'string' && id))]

/** One batch of a pool, in stable pool order. Shuffling happens inside the batch only. */
export function selectBatch(items, { knownIds = [], batchSize = 0, shuffle = true, random = Math.random } = {}) {
  const known = new Set(knownIds)
  const ids = idsOf(items).filter(id => !known.has(id))
  const size = batchSize > 0 ? batchSize : ids.length
  const batch = ids.slice(0, size)
  return { itemIds: shuffle ? shuffled(batch, random) : batch, restIds: ids.slice(size), poolSize: ids.length }
}

/** Retrying this batch never consumes the unpractised part of the original pool. */
export function missedBatch(round, knownIds) {
  const itemIds = summarize(round).wrong.map(entry => entry.itemId).filter(id => !knownIds.has(id))
  return { itemIds, restIds: round.restIds, retry: true }
}

export function createRound({ sessionId, listId = null, poolLabel, pool, itemIds, loop = true, restIds = [], modeOverride = null, retry = false }) {
  if (!itemIds.length) return null
  return {
    version: ROUND_VERSION, sessionId, listId, poolLabel, pool, loop,
    restIds, modeOverride, retry, failed: [],
    queue: itemIds.map(itemId => ({ itemId, copy: 0 })),
    index: 0, walkIndex: 0, cleared: new Set(), history: [], streak: 0, outbox: []
  }
}

export const currentEntry = round => round.queue[round.index] || null
export const isFinished = round => round.index >= round.queue.length
export const distinctIds = round => [...new Set(round.queue.map(entry => entry.itemId))]
export function progress(round) {
  const ids = new Set(distinctIds(round))
  return { cleared: [...round.cleared].filter(id => ids.has(id)).length, total: ids.size }
}

function hasPendingCopy(round, itemId) {
  return round.queue.slice(round.index + 1).some(entry => entry.itemId === itemId)
}

function requeueWrong(round, entry) {
  const kept = round.queue.filter((other, position) => position <= round.index || other.itemId !== entry.itemId)
  const queue = [...kept]
  let nextCopy = entry.copy
  for (const offset of LOOP_OFFSETS) {
    queue.splice(Math.min(round.index + offset, queue.length), 0, { itemId: entry.itemId, copy: ++nextCopy })
  }
  return queue
}

/** correct: true | false | null (skipped, counts as wrong). */
export function answer(round, correct, typed = '') {
  const entry = currentEntry(round)
  if (!entry) return round
  const cleared = new Set(round.cleared)
  const wrong = correct !== true
  const queue = wrong && round.loop ? requeueWrong(round, entry) : round.queue
  if (wrong) cleared.delete(entry.itemId)
  const done = !wrong ? !hasPendingCopy({ ...round, queue }, entry.itemId) : !round.loop
  if (done) cleared.add(entry.itemId)
  return {
    ...round, queue, cleared, index: round.index + 1,
    history: [...round.history, { itemId: entry.itemId, correct, typed, copy: entry.copy }],
    streak: wrong ? 0 : round.streak + 1
  }
}

export function setWalkIndex(round, walkIndex) {
  return { ...round, walkIndex }
}

export function previous(round) {
  return round.index > 0 ? { ...round, index: round.index - 1 } : round
}

/** Drop a word from the round: its copies vanish and it no longer counts toward progress. */
export function markKnown(round, itemId) {
  const removedBefore = round.queue.filter((entry, position) => entry.itemId === itemId && position < round.index).length
  const cleared = new Set(round.cleared)
  cleared.delete(itemId)
  const queue = round.queue.filter(entry => entry.itemId !== itemId)
  const playingId = distinctIds(round)[round.walkIndex]
  const remainingIds = distinctIds({ queue })
  const playingIndex = remainingIds.indexOf(playingId)
  return {
    ...round, cleared, queue,
    index: round.index - removedBefore,
    walkIndex: playingIndex >= 0 ? playingIndex : Math.min(round.walkIndex, Math.max(0, remainingIds.length - 1))
  }
}

/**
 * Answer given to the queue entry `back` steps before the current one (hold = 2 while a just-answered word is
 * still on screen). Null when that entry is the word on screen, so going back never shows its own answer.
 */
export function previousAnswer(round, back = 1) {
  const entry = round.queue[round.index - back]
  const shown = round.queue[round.index - back + 1]?.itemId ?? round.queue[round.index]?.itemId
  if (!entry || entry.itemId === shown) return null
  for (let n = round.history.length - 1; n >= 0; n--) {
    const answered = round.history[n]
    if (answered.itemId === entry.itemId && answered.copy === entry.copy) return answered
  }
  return null
}

/** First attempt per word decides accuracy; wrong words are those not first-try correct. */
export function summarize(round) {
  const ids = distinctIds(round)
  const first = new Map()
  for (const entry of round.history) if (!first.has(entry.itemId)) first.set(entry.itemId, entry)
  const firstTry = ids.filter(id => first.get(id)?.correct === true)
  const wrongEntries = ids.filter(id => first.has(id) && first.get(id).correct !== true)
    .map(id => ({ itemId: id, typed: first.get(id).typed, skipped: first.get(id).correct === null }))
  return { total: ids.length, correct: firstTry.length, wrong: wrongEntries, accuracy: ids.length ? firstTry.length / ids.length : 0 }
}

export function queueAnswer(round, command) {
  return { ...round, outbox: [...round.outbox, command] }
}

export function ackAnswer(round, requestId) {
  return { ...round, outbox: round.outbox.filter(command => command.requestId !== requestId) }
}

/** Only definitive rejections leave the automatic retry queue. Keep the original request. */
export function failAnswer(round, requestId, failureCode) {
  const command = round.outbox.find(entry => entry.requestId === requestId)
  if (!command || !UNSENDABLE_CODES.has(failureCode)) return round
  return { ...ackAnswer(round, requestId), failed: [...round.failed, { ...command, failureCode }] }
}

export function retryFailed(round) {
  const retried = round.failed.map(({ failureCode, ...command }) => command)
  return { ...round, failed: [], outbox: [...retried, ...round.outbox] }
}

export function roundSnapshot(round) {
  if (!round) return null
  if (isFinished(round) && !hasNextBatch(round) && !round.outbox.length && !round.failed.length) return null
  return serializeRound(round)
}

export function serializeRound(round) {
  return { ...round, cleared: [...round.cleared] }
}

const isId = value => typeof value === 'string' && value.length > 0

function validCommand(command) {
  return command && isId(command.requestId) && isId(command.itemId) && isId(command.sessionId)
    && (command.answeredAt == null || typeof command.answeredAt === 'string') && typeof command.skipped === 'boolean'
}

function restoreAnswers(saved) {
  const pending = Array.isArray(saved.outbox) ? saved.outbox.filter(validCommand) : []
  const rejected = Array.isArray(saved.failed) ? saved.failed.filter(validCommand) : []
  // Older clients parked transient errors in failed without recording a reason.
  const byId = new Map([...rejected, ...pending].map(command => [command.requestId, command]))
  const outbox = []
  const failed = []
  for (const command of byId.values()) {
    if (UNSENDABLE_CODES.has(command.failureCode)) failed.push(command)
    else outbox.push(command)
  }
  return { outbox, failed }
}

function restoreQueue(saved, available) {
  const queue = Array.isArray(saved.queue) ? saved.queue : []
  const kept = []
  let index = Number.isSafeInteger(saved.index) ? saved.index : 0
  queue.forEach((entry, position) => {
    if (isId(entry?.itemId) && available.has(entry.itemId)) kept.push({ itemId: entry.itemId, copy: Number(entry.copy) || 0 })
    else if (position < saved.index) index--
  })
  return { queue: kept, index: Math.max(0, Math.min(index, kept.length)) }
}

/** Snapshot -> round; unknown words are dropped. Returns null when nothing usable is left. */
export function restoreRound(saved, availableIds) {
  if (saved?.version !== ROUND_VERSION || !isId(saved.sessionId)) return null
  const available = new Set(availableIds)
  const { queue, index } = restoreQueue(saved, available)
  const { outbox, failed } = restoreAnswers(saved)
  const restIds = Array.isArray(saved.restIds) ? saved.restIds.filter(id => available.has(id)) : []
  if (!queue.length && !restIds.length && !outbox.length && !failed.length) return null
  return {
    version: ROUND_VERSION, sessionId: saved.sessionId, listId: saved.listId ?? null,
    poolLabel: typeof saved.poolLabel === 'string' ? saved.poolLabel : '',
    pool: saved.pool && typeof saved.pool === 'object' ? saved.pool : { kind: 'retry', listIds: [] },
    loop: saved.loop !== false,
    retry: saved.retry === true,
    restIds,
    modeOverride: typeof saved.modeOverride === 'string' ? saved.modeOverride : null,
    queue, index, outbox, failed,
    cleared: new Set((saved.cleared || []).filter(id => available.has(id))),
    history: (saved.history || []).filter(entry => isId(entry?.itemId)),
    streak: Number.isSafeInteger(saved.streak) ? saved.streak : 0,
    walkIndex: Number.isSafeInteger(saved.walkIndex) && saved.walkIndex >= 0
      ? Math.min(saved.walkIndex, Math.max(0, distinctIds({ queue }).length - 1)) : 0
  }
}

export function hasNextBatch(round) {
  return round.restIds.length > 0
}
