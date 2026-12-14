import assert from 'node:assert/strict'
import { test } from 'node:test'

const model = await import(new URL('../../../apps/writing-vue/src/modules/memory/memoryModel.js', import.meta.url))

const DAY = 86_400_000
const NOW = new Date(2026, 11, 13, 12).getTime()
const review = (dueDays, grade, stability = 4) => ({
  stability,
  lastReviewedAt: new Date(NOW - 2 * DAY).toISOString(),
  dueAt: new Date(NOW + dueDays * DAY).toISOString(),
  lastGrade: grade
})

test('recall is 90% after exactly one stability', () => {
  assert.ok(Math.abs(model.retrievability(5, 5) - 0.9) < 1e-9)
  assert.equal(model.retrievability(5, 0), 1)
})

test('summary counts bins, due and the next seven days', () => {
  const reviews = [null, review(-1, 0), review(0, 1), review(1, 2), review(3, 3), review(3, 3), review(9, 3)]
  const summary = model.summarizeMemory(reviews, NOW)
  assert.deepEqual(summary.bins, { new: 1, 0: 1, 1: 1, 2: 1, 3: 3 })
  assert.equal(summary.due, 2)
  assert.deepEqual(summary.week, [1, 0, 2, 0, 0, 0, 0])
})
