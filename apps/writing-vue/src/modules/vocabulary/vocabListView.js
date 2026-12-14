import { isDue, memoryBin } from '../memory/memoryModel.js'
/**
 * Vocabulary list view-model: status counts, order and filtering.
 * Pure functions only; callers own the data and every input stays untouched.
 */

const STATUS = Object.freeze({ due: 'due', fresh: 'fresh', scheduled: 'scheduled' })
const STATUS_RANK = Object.freeze({ due: 0, fresh: 1, scheduled: 2 })

function parseTime(value) {
  const parsed = Date.parse(value)
  return Number.isFinite(parsed) ? parsed : null
}

/**
 * A word without a review is fresh. A malformed due time is scheduled rather
 * than fresh so it never pollutes the queue.
 */
export function vocabStatus(item, nowMs) {
  const dueAt = parseTime(item.review?.dueAt)
  if (dueAt !== null && dueAt <= nowMs) return STATUS.due
  if (!item.review) return STATUS.fresh
  return STATUS.scheduled
}

export function vocabCounts(items, nowMs) {
  let due = 0
  let fresh = 0
  for (const item of items) {
    const status = vocabStatus(item, nowMs)
    if (status === STATUS.due) due += 1
    else if (status === STATUS.fresh) fresh += 1
  }
  return { total: items.length, due, fresh }
}

function sortKey(item, status) {
  if (status === STATUS.fresh) {
    const createdAt = parseTime(item.createdAt)
    return createdAt === null ? Infinity : -createdAt
  }
  const dueAt = parseTime(item.review?.dueAt)
  return dueAt === null ? Infinity : dueAt
}

/** Due words by dueAt, then fresh words newest first, then scheduled words. */
export function sortVocabRows(items, nowMs) {
  return items
    .map((item, index) => {
      const status = vocabStatus(item, nowMs)
      return { item, status, index, key: sortKey(item, status) }
    })
    .sort((left, right) => (
      STATUS_RANK[left.status] - STATUS_RANK[right.status]
      || left.key - right.key
      || left.index - right.index
    ))
    .map((row) => row.item)
}

/** Overview selection: '' (all), 'new', a grade 0..3 or 'due'. */
export function matchesBin(item, bin, nowMs) {
  if (bin === '') return true
  if (bin === 'due') return isDue(item.review, nowMs)
  return memoryBin(item.review ?? null) === bin
}

const dueTime = item => item.review ? Date.parse(item.review.dueAt) : Infinity

/** Sort orders of the word list: soonest due (new last), most forgotten, alphabetical. */
export const WORD_SORTERS = Object.freeze({
  due: (left, right) => dueTime(left) - dueTime(right),
  lapses: (left, right) => (right.review?.lapses ?? 0) - (left.review?.lapses ?? 0),
  term: (left, right) => left.term.localeCompare(right.term, 'en')
})
