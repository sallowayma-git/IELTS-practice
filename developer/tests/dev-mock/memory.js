// The scheduler and review queue for the browser preview. The real ones are
// crates/ielts-domain/src/srs.rs, crates/ielts-db/src/review_schedule.rs and
// crates/ielts-db/src/review_queue.rs; this keeps their rules, not their checks.
import { retrievability } from '../../../apps/writing-vue/src/modules/memory/memoryModel.js'
import { localDayOf } from '../../../apps/writing-vue/src/modules/checklist/checklistCore.js'

const W = [0.212, 1.2931, 2.3065, 8.2956, 6.4133, 0.8334, 3.0194, 0.001, 1.8722, 0.1666, 0.796, 1.4835, 0.0614, 0.2629,
  1.6483, 0.6014, 1.8729, 0.5425, 0.0912, 0.0658, 0.1542]
const MAX_DAYS = 90
const DAILY_GOAL = 2
const PASSAGE_MIN_DAYS = 3
const DAY_MS = 86_400_000

const clampDifficulty = value => Math.min(10, Math.max(1, value))
const firstDifficulty = grade => W[4] - Math.exp(W[5] * grade) + 1

function nextMemory({ stability: s, difficulty: d }, grade, days) {
  const recall = retrievability(s, days)
  const growth = Math.exp(W[8]) * (11 - d) * s ** -W[9] * (Math.exp((1 - recall) * W[10]) - 1)
  const forgotten = Math.min(W[11] * d ** -W[12] * ((s + 1) ** W[13] - 1) * Math.exp((1 - recall) * W[14]), s / Math.exp(W[17] * W[18]))
  const stability = [
    forgotten,
    Math.max(W[1], Math.sqrt(Math.min(s, MAX_DAYS) * forgotten)),
    s * (1 + growth),
    s * (1 + growth * W[16])
  ][grade]
  const moved = d - W[6] * (grade - 2) * (10 - d) / 9
  return { stability: Math.max(0.001, stability), difficulty: clampDifficulty(W[7] * firstDifficulty(3) + (1 - W[7]) * moved) }
}

const midnight = (time, days = 0) => {
  const date = new Date(time)
  date.setHours(0, 0, 0, 0)
  date.setDate(date.getDate() + days)
  return date
}

/** The state after `grade` at `at`, or null when that local day already counted. */
export function advance(old, grade, at, minDays = 1) {
  const elapsed = old ? Math.round((midnight(at) - midnight(old.lastReviewedAt)) / DAY_MS) : 0
  if (old && elapsed <= 0) return null
  const memory = old ? nextMemory(old, grade, elapsed) : { stability: W[grade], difficulty: clampDifficulty(firstDifficulty(grade)) }
  const intervalDays = Math.max(minDays, Math.min(MAX_DAYS, Math.max(1, Math.round(memory.stability))))
  return {
    ...memory,
    intervalDays,
    dueAt: midnight(at, intervalDays).toISOString(),
    lastReviewedAt: new Date(at).toISOString(),
    lastGrade: grade,
    correctCount: grade >= 2 ? (old?.correctCount ?? 0) + 1 : 0,
    lapses: (old?.lapses ?? 0) + Number(grade === 0)
  }
}

/** SM-2 or FSRS fields of an exported word; null when it was never reviewed. */
export function restoredReview(word) {
  if (!word.lastReviewed) return null
  const stability = word.stability ?? Math.max(1, word.interval ?? 1)
  const lastReviewedAt = new Date(word.lastReviewed).toISOString()
  return {
    stability,
    difficulty: word.difficulty ?? 5,
    intervalDays: Math.max(1, Math.round(word.interval ?? stability)),
    dueAt: word.nextReview ? new Date(word.nextReview).toISOString() : lastReviewedAt,
    lastReviewedAt,
    lastGrade: word.lastGrade ?? 2,
    correctCount: word.correctCount ?? 0,
    lapses: word.lapses ?? 0
  }
}

const gradeOf = ({ correctCount, questionCount }) => {
  const share = correctCount / questionCount
  return Number(share >= 0.6) + Number(share >= 0.75) + Number(share >= 0.9)
}

export function createReviewQueue(fail, history) {
  const ratings = new Map() // assetId -> Map(day -> { grade, at })

  function entryOf(assetId, attempts, today) {
    const days = new Map()
    for (const attempt of attempts) {
      const day = localDayOf(attempt.submittedAt)
      if (!days.has(day)) days.set(day, { at: attempt.submittedAt, grade: gradeOf(attempt), perfect: attempt.correctCount === attempt.questionCount })
    }
    for (const [day, { grade, at }] of ratings.get(assetId) ?? []) {
      days.set(day, { at, grade: days.has(day) ? grade : Math.min(grade, 2), perfect: false })
    }
    const verdicts = [...days].sort(([a], [b]) => a.localeCompare(b))
    const start = verdicts.findIndex(([, verdict]) => !verdict.perfect)
    if (start < 0) return null
    const counted = verdicts.slice(start)
    const review = counted.reduce((old, [, { grade, at }]) => advance(old, grade, at, PASSAGE_MIN_DAYS) ?? old, null)
    const last = attempts.at(-1)
    return {
      assetId, activity: last.activity, title: last.title, category: last.category ?? null, review,
      reviewedToday: counted.length > 1 && counted.at(-1)[0] === today,
      ratedToday: ratings.get(assetId)?.get(today)?.grade ?? null,
      attemptCount: attempts.length,
      last: { attemptId: last.id, suiteId: last.suiteId ?? null, submittedAt: last.submittedAt,
        correctCount: last.correctCount, questionCount: last.questionCount }
    }
  }

  function read() {
    const today = localDayOf(Date.now())
    const byAsset = new Map()
    const rows = history().filter(item => ['reading', 'listening'].includes(item.activity) && item.assetId
      && item.mode !== 'memorize' && Number.isFinite(item.correctCount) && item.questionCount > 0)
      .sort((a, b) => a.submittedAt.localeCompare(b.submittedAt))
    for (const row of rows) byAsset.set(row.assetId, [...(byAsset.get(row.assetId) ?? []), row])
    const wrong = ({ last }) => last.questionCount - last.correctCount
    const items = [...byAsset].map(([assetId, attempts]) => entryOf(assetId, attempts, today)).filter(Boolean)
      .sort((a, b) => a.review.dueAt.localeCompare(b.review.dueAt) || wrong(b) - wrong(a) || a.assetId.localeCompare(b.assetId))
    return { today, dailyGoal: DAILY_GOAL, items }
  }

  function rate({ assetId, grade }) {
    if (!read().items.some(item => item.assetId === assetId)) throw fail('review_queue.rejected', '这篇不在复盘队列里')
    const days = ratings.get(assetId) ?? new Map()
    const now = new Date().toISOString()
    if (grade === null) days.delete(localDayOf(now))
    else days.set(localDayOf(now), { grade, at: now })
    ratings.set(assetId, days)
    return read()
  }

  return { read, rate }
}
