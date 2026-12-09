import assert from 'node:assert/strict'
import { test } from 'node:test'
import {
  gradeLabel,
  previousAnswer,
  previousAnswerLine,
  relativeTime,
  spellingDetail
} from '../../../apps/writing-vue/src/modules/vocabulary/vocabAnswerHistory.js'

const NOW = new Date(2026, 10, 14, 12, 0, 0)
const at = (day, hour, minute) => new Date(2026, 10, day, hour, minute).toISOString()

test('relative time buckets', () => {
  assert.equal(relativeTime(at(14, 9, 5), NOW), '今天 09:05')
  assert.equal(relativeTime(at(13, 23, 59), NOW), '昨天 23:59')
  assert.equal(relativeTime(at(11, 8, 0), NOW), '3 天前')
  assert.equal(relativeTime(at(8, 8, 0), NOW), '6 天前')
  assert.equal(relativeTime(at(7, 8, 0), NOW), '2026-11-07')
  assert.equal(relativeTime('not a date', NOW), '')
})

test('grade labels map 0-3 to recognition names', () => {
  assert.deepEqual([3, 2, 1, 0].map(gradeLabel), ['很熟', '认识', '模糊', '不认识'])
  assert.equal(gradeLabel(9), '')
})

test('spelling detail shows the answer, skip and misses', () => {
  assert.equal(spellingDetail({ skipped: false, spellingAnswer: 'abandon', spellingMisses: 0 }), 'abandon')
  assert.equal(spellingDetail({ skipped: false, spellingAnswer: 'abandn', spellingMisses: 2 }), 'abandn · 错 2 次')
  assert.equal(spellingDetail({ skipped: true, spellingAnswer: null, spellingMisses: 0 }), '跳过拼写')
  assert.equal(spellingDetail({ skipped: true, spellingAnswer: null, spellingMisses: 1 }), '跳过拼写 · 错 1 次')
})

test('previous answer skips the answer just given', () => {
  const records = [
    { id: 'now', recognition: 3, answeredAt: at(14, 11, 0) },
    { id: 'old', recognition: 1, answeredAt: at(13, 10, 30) },
    { id: 'older', recognition: 0, answeredAt: at(10, 10, 30) }
  ]
  assert.equal(previousAnswer(records, 'now').id, 'old')
  assert.equal(previousAnswerLine(records, 'now', NOW), '上次：模糊 · 昨天 10:30')
  assert.equal(previousAnswer([records[0]], 'now'), null)
  assert.equal(previousAnswerLine([records[0]], 'now', NOW), '')
  assert.equal(previousAnswerLine([], 'now', NOW), '')
})
