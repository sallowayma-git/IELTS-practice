import { daysUntilDue } from '../memory/memoryModel.js'
import { listeningReviewRoute, readingReviewRoute } from '../history/records.js'

const isDue = (entry, now) => !entry.reviewedToday && daysUntilDue(entry.review, now) <= 0

/**
 * Split the queue the way the page shows it: the day's quota of due passages
 * (daily goal minus what was already reviewed today), the other due ones, and
 * everything not yet due. The server's order is kept inside each part.
 */
export function splitQueue(queue, now = Date.now()) {
  const items = queue?.items ?? []
  const goal = queue?.dailyGoal ?? 0
  const done = items.filter(entry => entry.reviewedToday).length
  const due = items.filter(entry => isDue(entry, now))
  const slots = Math.max(0, goal - done)
  return {
    goal,
    done,
    today: due.slice(0, slots),
    queued: due.slice(slots),
    later: items.filter(entry => !isDue(entry, now))
  }
}

/** The next passage due today, other than the one just rated. */
export function nextDueEntry(queue, assetId, now = Date.now()) {
  return splitQueue(queue, now).today.find(entry => entry.assetId !== assetId) ?? null
}

/** `bin` is '' (everything), 'due', or a last grade 0..3. */
export function matchBin(entry, bin, now = Date.now()) {
  if (bin === '') return true
  if (bin === 'due') return daysUntilDue(entry.review, now) <= 0
  return entry.review.lastGrade === bin
}

/** Review page of the last attempt, flagged so it shows the rating bar. */
export function reviewRoute(entry) {
  const item = { assetId: entry.assetId, sessionId: entry.last.attemptId, suiteId: entry.last.suiteId }
  const route = entry.activity === 'listening' ? listeningReviewRoute(item) : readingReviewRoute(item)
  return route && { ...route, query: { ...route.query, review: '1' } }
}

export function redoRoute(entry) {
  return { name: entry.activity === 'listening' ? 'PracticeListening' : 'PracticeReading', params: { assetId: entry.assetId } }
}
