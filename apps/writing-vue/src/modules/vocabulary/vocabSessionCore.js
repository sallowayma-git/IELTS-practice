/**
 * Vocabulary session queue: due words first, then never-scheduled words.
 * Pure state transitions only. The caller owns persistence and must submit a
 * backend review exactly once per item flagged `needsReview`.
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
const INITIAL_EASE = { good: 2.5, hard: 1.8 }
const INTRA_EASE_CHANGE = { easy: 0.15, good: 0.05, hard: -0.1, wrong: -0.1 }

function emptyStats() {
  return Object.fromEntries(RATINGS.map((rating) => [rating, 0]))
}

function hasDueAt(item) {
  const dueAt = item.review?.dueAt
  return dueAt !== null && dueAt !== undefined
}

// The backend writes last_reviewed_at on the first review but leaves due_at
// NULL until the second one schedules an interval. Checking only
// lastReviewedAt would strand that word: it is neither due nor fresh, so it
// leaves the queue forever. A missing due_at is still first contact.
function isFirstContact(item) {
  return !item.review?.lastReviewedAt || !hasDueAt(item)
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
    else if (isFirstContact(item)) fresh.push(item)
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
    stats: emptyStats(),
    dueTotal: dueSelection.length,
    freshTotal: freshSelection.length,
    duePending: due.length,
    batchSize: Math.max(1, batchSize),
    batchNumber: 1,
    batchTotal: first.batch.length,
    batchCompleted: 0,
    pauseBetweenBatches,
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
    batchCompleted: 0
  }
}

export function rateRecall(session, rating) {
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
    spellingMisses: 0
  }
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

function finalGrade(session, skipped) {
  if (skipped || session.spellingMisses >= 3) return 'wrong'
  if (session.spellingMisses >= 2) return 'hard'
  if (session.spellingMisses === 1 && session.recognition === 'easy') return 'good'
  return session.recognition || 'wrong'
}

function cycleAfter(item, grade) {
  if (!item.cycleType) {
    const cycles = hasEase(item)
      ? (grade === 'wrong' ? 1 : 0)
      : (grade === 'easy' ? 0 : 1)
    return { cycleType: grade === 'hard' || grade === 'good' ? 'normal' : null, intraCycles: cycles }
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

function hasEase(item) {
  return item.review?.initialized ?? Boolean(item.review?.lastReviewedAt)
}

// Only the difficulty shown between retests is projected here. The final
// score and due date come from the backend's replay of the same grades.
function provisionalEaseAfter(item, grade) {
  const clamp = ease => Math.max(1.3, Math.min(3, ease))
  if (item.cycleType) return clamp(item.provisionalEase + INTRA_EASE_CHANGE[grade])
  if (!hasEase(item)) return INITIAL_EASE[grade]
  const ease = item.review.ease || 2.5
  // The first scheduled Good/Hard answer still uses standard SM-2.
  const miss = grade === 'hard' ? 2 : 1
  return clamp(ease + (0.1 - miss * (0.08 + miss * 0.02)))
}

function finalize(session, { skipped = false } = {}) {
  const item = session.current
  const grade = finalGrade(session, skipped)
  const intraGrades = item.intraGrades || []
  const { cycleType, intraCycles } = cycleAfter(item, grade)
  const needsReview = cycleType === null
  const provisionalEase = cycleType ? provisionalEaseAfter(item, grade) : null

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
      provisionalEase,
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
    stats: needsReview
      ? { ...session.stats, [grade]: session.stats[grade] + 1 }
      : session.stats,
    batchCompleted: session.batchCompleted + Number(needsReview),
    lastResult: {
      id: item.id,
      grade,
      needsReview,
      requeued: !needsReview,
      cycleType,
      previousCycleType: item.cycleType || null,
      intraCycles,
      provisionalEase,
      feedbackKind: grade === 'wrong' ? 'wrong' : session.spellingMisses > 0 ? 'near' : 'correct',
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
  skip
}
