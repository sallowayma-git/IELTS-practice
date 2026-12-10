import assert from 'node:assert/strict'
import test from 'node:test'
import { mergeLibraryProgress } from '../../../apps/writing-vue/src/modules/practice-library/libraryProgress.js'

test('online-only row keeps its accuracy', () => {
  const merged = mergeLibraryProgress(undefined, { attemptCount: 2, averageAccuracy: 0.5, timedAttemptCount: 2, totalDurationMs: 200 })
  assert.equal(merged.attemptCount, 2)
  assert.equal(merged.averageAccuracy, 0.5)
  assert.equal(merged.averageDurationMs, 100)
})

test('accuracy is attempt-weighted and ignores a missing side', () => {
  const both = mergeLibraryProgress(
    { attemptCount: 1, averageAccuracy: 1, flag: 'x' },
    { attemptCount: 3, averageAccuracy: 0.6 }
  )
  assert.ok(Math.abs(both.averageAccuracy - 0.7) < 1e-9)
  assert.equal(both.flag, 'x')
  const oneSide = mergeLibraryProgress({ attemptCount: 1, averageAccuracy: null }, { attemptCount: 3, averageAccuracy: 0.6 })
  assert.equal(oneSide.averageAccuracy, 0.6)
  const neither = mergeLibraryProgress({ attemptCount: 1 }, { attemptCount: 1 })
  assert.equal(neither.averageAccuracy, null)
  assert.equal(neither.averageDurationMs, null)
})
