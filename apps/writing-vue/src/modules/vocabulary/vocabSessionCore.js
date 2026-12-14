/**
 * Vocabulary session queue: due words first, then never-scheduled words.
 * Pure state transitions only. The caller submits every answer; the backend
 * schedules a word from its first answer of the round. Later answers are
 * same-day retests and never move the schedule.
 *
 * Grades are the numeric backend contract (0 wrong, 1 hard, 2 good, 3 easy).
 */

export const BATCH_SIZE = 24
export const DEFAULT_REVIEW_LIMIT = 100
export const DEFAULT_NEW_LIMIT = 20
export const MAX_INTRA_CYCLES = 12

export const GRADE = Object.freeze({
  wrong: 0,
  hard: 1,
  good: 2,
  easy: 3
})

const RATINGS = Object.freeze(Object.keys(GRADE))

function emptyStats() {
  return Object.fromEntries(RATINGS.map((rating) => [rating, 0]))
}

/**
 * Split words into a review queue. Scheduled words whose due time has not
 * arrived are intentionally omitted: they are neither due nor fresh.
 */
export function buildQueue(items, nowMs) {
  const due = []
  const fresh = []

  items.forEach((item, index) => {
    const dueAt = Date.parse(item.review?.dueAt)
    if (Number.isFinite(dueAt) && dueAt <= nowMs) due.push({ item, dueAt, index })
    else if (!item.review) fresh.push(item)
  })

  due.sort((left, right) => left.dueAt - right.dueAt
    || (left.item.review?.correctCount || 0) - (right.item.review?.correctCount || 0)
    || left.index - right.index)

  const dueItems = due.map((entry) => entry.item)
  return {
    due: dueItems,
    fresh,
    backlog: dueItems.concat(fresh)
  }
}

function startBatch(backlog, batchSize) {
  const nextBacklog = backlog.slice()
  const nextBatch = nextBacklog.splice(0, batchSize)
  return { batch: nextBatch, backlog: nextBacklog }
}

export function createSession(items, {
  now = Date.now(),
  batchSize = BATCH_SIZE,
  reviewLimit = DEFAULT_REVIEW_LIMIT,
  newLimit = DEFAULT_NEW_LIMIT,
  pauseBetweenBatches = false,
  preferNew = false,
  sessionId = null,
  random = null
} = {}) {
  const { due, fresh } = buildQueue(items, now)
  const dueSelection = preferNew ? [] : due.slice(0, reviewLimit)
  const preferredNewLimit = newLimit > 0 ? newLimit : BATCH_SIZE
  const availableForNew = preferNew ? preferredNewLimit : Math.max(reviewLimit - dueSelection.length, 0) || preferredNewLimit
  const freshSelection = fresh.slice(0, availableForNew)
  const first = startBatch(dueSelection.concat(freshSelection), Math.max(1, batchSize))
  const current = first.batch[0] || null
  return {
    ...first,
    current,
    stage: current ? 'recall' : 'complete',
    recognition: null,
    spellingMisses: 0,
    peeked: false,
    mistaken: false,
    stats: emptyStats(),
    dueTotal: dueSelection.length,
    freshTotal: freshSelection.length,
    duePending: due.length,
    batchSize: Math.max(1, batchSize),
    batchNumber: 1,
    batchTotal: first.batch.length,
    batchCompleted: 0,
    batchIds: first.batch.map(item => item.id),
    completedIds: [],
    pauseBetweenBatches,
    sessionId,
    random
  }
}

export function nextBatch(session, batchSize = session.batchSize) {
  if (session.stage !== 'batch-finished') return session
  const next = startBatch(session.backlog, batchSize)
  return {
    ...session,
    ...next,
    current: next.batch[0] || null,
    stage: next.batch.length ? 'recall' : 'complete',
    batchSize,
    batchNumber: session.batchNumber + 1,
    batchTotal: next.batch.length,
    batchCompleted: 0,
    batchIds: next.batch.map(item => item.id),
    completedIds: []
  }
}

/** Honest per-batch progress: finished, being retested, not yet touched. */
export function batchProgress(session) {
  const total = session.batchIds.length
  const done = session.completedIds.length
  const retesting = session.batch.filter(item => item.requeued || item.cycleType).length
  return { total, done, retesting, untouched: Math.max(0, total - done - retesting) }
}

const SNAPSHOT_VERSION = 1

function retestFields(item) {
  return {
    id: item.id,
    cycleType: item.cycleType ?? null,
    intraCycles: item.intraCycles ?? 0,
    intraGrades: item.intraGrades ?? [],
    requeued: Boolean(item.requeued)
  }
}

/** Plain JSON snapshot: word ids plus retest fields, never word objects. */
export function serializeSession(session) {
  return {
    version: SNAPSHOT_VERSION,
    sessionId: session.sessionId ?? null,
    batchNumber: session.batchNumber,
    batchSize: session.batchSize,
    batchTotal: session.batchTotal,
    batchCompleted: session.batchCompleted,
    dueTotal: session.dueTotal,
    freshTotal: session.freshTotal,
    duePending: session.duePending,
    stats: { ...session.stats },
    batchIds: [...session.batchIds],
    completedIds: [...session.completedIds],
    batch: session.batch.map(retestFields),
    backlog: session.backlog.map(item => item.id)
  }
}

function restoreBatchItem(entry, byId) {
  const item = byId.get(entry?.id)
  if (!item) return null
  return entry.requeued ? { ...item, ...retestFields(entry) } : item
}

function number(value, fallback) {
  return Number.isFinite(value) ? value : fallback
}

/**
 * Rebuild a session from a snapshot and the current items. Ids that no longer
 * exist are dropped. Half-finished spelling or feedback is discarded. An
 * empty round stays available while it has answers to save.
 */
export function restoreSession(snapshot, items, { pauseBetweenBatches = false, random = null } = {}) {
  if (snapshot?.version !== SNAPSHOT_VERSION) return null
  const byId = new Map(items.map(item => [item.id, item]))
  const known = ids => (Array.isArray(ids) ? ids : []).filter(id => byId.has(id))
  const batch = (Array.isArray(snapshot.batch) ? snapshot.batch : [])
    .map(entry => restoreBatchItem(entry, byId)).filter(Boolean)
  const backlog = known(snapshot.backlog).map(id => byId.get(id))
  const hasPendingAnswers = Array.isArray(snapshot.pending) && snapshot.pending.length > 0
  if (!batch.length && !backlog.length && !hasPendingAnswers) return null

  const batchIds = known(snapshot.batchIds)
  const completedIds = known(snapshot.completedIds)
  return {
    batch,
    backlog,
    current: batch[0] || null,
    stage: batch.length ? 'recall' : backlog.length ? 'batch-finished' : 'complete',
    recognition: null,
    spellingMisses: 0,
    peeked: false,
    mistaken: false,
    stats: { ...emptyStats(), ...snapshot.stats },
    dueTotal: number(snapshot.dueTotal, 0),
    freshTotal: number(snapshot.freshTotal, 0),
    duePending: number(snapshot.duePending, 0),
    batchSize: Math.max(1, number(snapshot.batchSize, BATCH_SIZE)),
    batchNumber: Math.max(1, number(snapshot.batchNumber, 1)),
    batchTotal: batchIds.length,
    batchCompleted: completedIds.length,
    batchIds,
    completedIds,
    pauseBetweenBatches,
    sessionId: typeof snapshot.sessionId === 'string' ? snapshot.sessionId : null,
    random
  }
}

/** `peeked`: the definition was opened before rating, so the answer is not a clean recall. */
export function rateRecall(session, rating, { peeked = false } = {}) {
  if (!RATINGS.includes(rating)) {
    throw new Error(`invalid vocabulary rating: ${String(rating)}`)
  }
  if (session.stage !== 'recall' || !session.current) {
    throw new Error(`rateRecall requires stage "recall" (received "${session.stage}")`)
  }
  return {
    ...session,
    stage: 'spelling',
    recognition: rating,
    spellingMisses: 0,
    peeked,
    mistaken: false
  }
}

/** "I misremembered": the definition showed the recall was wrong. Spelling continues. */
export function markMistaken(session) {
  if (session.stage !== 'spelling' || !session.current) {
    throw new Error(`markMistaken requires stage "spelling" (received "${session.stage}")`)
  }
  return { ...session, mistaken: true }
}

export function submitSpelling(session, typed) {
  if (session.stage !== 'spelling' || !session.current) {
    throw new Error(`submitSpelling requires stage "spelling" (received "${session.stage}")`)
  }

  const expected = String(session.current.term ?? '').trim().toLowerCase()
  const actual = String(typed ?? '').trim().toLowerCase()
  if (!actual) return session
  if (actual === expected) return finalize(session)

  const spellingMisses = session.spellingMisses + 1
  const missed = { ...session, spellingMisses }
  return spellingMisses >= 3 ? finalize(missed) : missed
}

export function skip(session) {
  if (session.stage === 'complete' || !session.current) {
    throw new Error('skip requires a current word')
  }
  return finalize(session, { skipped: true })
}

const GRADE_NAMES = Object.freeze(RATINGS)

// Evidence can only lower the self rating, so the final grade is the lowest cap.
function gradeCaps(session, skipped) {
  const top = GRADE.easy
  return {
    self: GRADE[session.recognition] ?? GRADE.wrong,
    peek: session.peeked ? GRADE.hard : top,
    spelling: top - Math.min(session.spellingMisses, 3),
    skip: skipped ? GRADE.wrong : top,
    mistaken: session.mistaken ? GRADE.wrong : top
  }
}

function cycleAfter(item, grade) {
  if (!item.cycleType) {
    return grade === 'easy' ? { cycleType: null, intraCycles: 0 } : { cycleType: 'normal', intraCycles: 1 }
  }

  const cycles = item.intraCycles + 1
  if (item.cycleType === 'easy_verification') {
    return grade === 'easy'
      ? { cycleType: null, intraCycles: cycles }
      : { cycleType: 'normal', intraCycles: 1 }
  }
  if (grade === 'easy') return { cycleType: 'easy_verification', intraCycles: 0 }
  return { cycleType: cycles < MAX_INTRA_CYCLES ? 'normal' : null, intraCycles: cycles }
}

function finalize(session, { skipped = false } = {}) {
  const item = session.current
  const caps = gradeCaps(session, skipped)
  const grade = GRADE_NAMES[Math.min(...Object.values(caps))]
  const reasons = Object.keys(caps).filter(key => key !== 'self' && caps[key] < caps.self)
  const intraGrades = item.intraGrades || []
  const { cycleType, intraCycles } = cycleAfter(item, grade)
  const needsReview = cycleType === null
  // The first answer of the round is the one that schedules the word.
  const firstGrade = intraGrades.length ? GRADE_NAMES[intraGrades[0]] : grade

  const batch = session.batch.slice(1)
  if (cycleType) {
    const random = session.random || Math.random
    const gap = cycleType === 'easy_verification'
      ? Math.floor(random() * 11) + 20
      : Math.floor(random() * 6) + 3
    batch.splice(Math.min(gap, batch.length), 0, {
      ...item,
      cycleType,
      intraCycles,
      intraGrades: [...intraGrades, GRADE[grade]],
      requeued: true
    })
  }

  const finished = {
    ...session,
    batch,
    current: batch[0] || null,
    stage: batch.length ? 'recall' : session.backlog.length ? 'batch-finished' : 'complete',
    recognition: null,
    spellingMisses: 0,
    peeked: false,
    mistaken: false,
    stats: needsReview
      ? { ...session.stats, [firstGrade]: session.stats[firstGrade] + 1 }
      : session.stats,
    batchCompleted: session.batchCompleted + Number(needsReview),
    completedIds: needsReview ? [...session.completedIds, item.id] : session.completedIds,
    lastResult: {
      id: item.id,
      grade,
      firstGrade,
      first: !item.cycleType,
      needsReview,
      requeued: !needsReview,
      cycleType,
      previousCycleType: item.cycleType || null,
      intraCycles,
      self: session.recognition,
      reasons,
      intraGrades
    }
  }
  return session.pauseBetweenBatches ? finished : nextBatch(finished)
}

export default {
  BATCH_SIZE,
  GRADE,
  buildQueue,
  createSession,
  nextBatch,
  rateRecall,
  submitSpelling,
  skip,
  batchProgress,
  serializeSession,
  restoreSession
}
