/**
 * What the interface needs to know about a stored memory. The schedule itself
 * is computed in Rust (`ielts-domain/src/srs.rs`); only the forgetting curve is
 * repeated here, to draw it.
 *
 * A review is `{ stability, difficulty, intervalDays, dueAt, lastReviewedAt,
 * lastGrade, correctCount, lapses }`, or null for something never reviewed.
 */

/** Chance of recall at which a review falls due. */
export const TARGET_RETENTION = 0.9
/** Stored grades, weakest first. */
export const GRADES = Object.freeze([0, 1, 2, 3])

const DAY_MS = 86_400_000
const DECAY = -0.1542
const FACTOR = TARGET_RETENTION ** (1 / DECAY) - 1

/** Chance of recall `days` after a review that left `stability`. */
export function retrievability(stability, days) {
  return (1 + FACTOR * Math.max(0, days) / stability) ** DECAY
}

/** Chance of recalling it right now, or null when it was never reviewed. */
export function recallNow(review, now = Date.now()) {
  if (!review) return null
  return retrievability(review.stability, (now - Date.parse(review.lastReviewedAt)) / DAY_MS)
}

export function isDue(review, now = Date.now()) {
  return Boolean(review) && Date.parse(review.dueAt) <= now
}

/** Whole local days from today to the due day; 0 or less means due. */
export function daysUntilDue(review, now = Date.now()) {
  const midnight = time => new Date(time).setHours(0, 0, 0, 0)
  return Math.round((midnight(Date.parse(review.dueAt)) - midnight(now)) / DAY_MS)
}

/** `'new'`, or the last grade (0 forgot, 1 vague, 2 good, 3 easy). */
export function memoryBin(review) {
  return review ? review.lastGrade : 'new'
}

/**
 * Totals for the overview: `bins.new`, `bins[0..3]`, `due` (today and overdue)
 * and `week`, the number falling due on each of the next seven days.
 */
export function summarizeMemory(reviews, now = Date.now()) {
  const summary = { total: reviews.length, bins: { new: 0, 0: 0, 1: 0, 2: 0, 3: 0 }, due: 0, week: Array(7).fill(0) }
  for (const review of reviews) {
    summary.bins[memoryBin(review)]++
    if (!review) continue
    const days = daysUntilDue(review, now)
    if (days <= 0) summary.due++
    else if (days <= 7) summary.week[days - 1]++
  }
  return summary
}
