import assert from 'node:assert/strict'
import { test } from 'node:test'

const queue = await import(new URL('../../../apps/writing-vue/src/modules/review-queue/reviewQueueModel.js', import.meta.url))

const DAY = 86_400_000
const NOW = new Date(2026, 11, 13, 12).getTime()
const entry = (assetId, dueDays, extra = {}) => ({
  assetId,
  activity: 'reading',
  reviewedToday: false,
  review: { stability: 3, lastGrade: 1, lastReviewedAt: new Date(NOW - DAY).toISOString(), dueAt: new Date(NOW + dueDays * DAY).toISOString() },
  last: { attemptId: `a-${assetId}`, suiteId: null },
  ...extra
})

test('today gets the daily goal minus what was reviewed already', () => {
  const items = [entry('a', -1), entry('b', 0), entry('c', 0), entry('d', 2), entry('e', 0, { reviewedToday: true })]
  const parts = queue.splitQueue({ dailyGoal: 2, items }, NOW)
  assert.deepEqual(parts.today.map(item => item.assetId), ['a'])
  assert.deepEqual(parts.queued.map(item => item.assetId), ['b', 'c'])
  assert.deepEqual(parts.later.map(item => item.assetId), ['d', 'e'])
  assert.equal(parts.done, 1)
})

test('review routes carry the flag and redo routes do not', () => {
  const suite = entry('s', 0, { last: { attemptId: 'x', suiteId: 'suite-1' } })
  assert.deepEqual(queue.reviewRoute(suite).query, { suiteSessionId: 'suite-1', review: '1' })
  assert.equal(queue.reviewRoute(entry('l', 0, { activity: 'listening' })).name, 'PracticeListeningReview')
  assert.equal(queue.redoRoute(suite).query, undefined)
})

test('the next passage skips the one just rated', () => {
  const items = [entry('a', 0), entry('b', 0)]
  assert.equal(queue.nextDueEntry({ dailyGoal: 2, items }, 'a', NOW).assetId, 'b')
})
