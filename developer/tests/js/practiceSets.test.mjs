import assert from 'node:assert/strict'
import { test } from 'node:test'
import {
  errorKey, isBlocked, itemState, moveEntry, needsRecording, nextItem, practiceRoute, reviewRoute,
  searchPapers, summarize
} from '../../../apps/writing-vue/src/modules/practice-sets/practiceSets.js'
import { practiceSetMessages } from '../../../apps/writing-vue/src/i18n/messages/practice-sets.js'

const item = (activity, extra = {}) => ({
  activity, assetId: 'a', title: 'A', taskType: null, openedAt: null, attemptId: null,
  submittedAt: null, correctCount: null, questionCount: null, scoreValue: null, ...extra
})

test('the next member is the first without a submission', () => {
  const items = [item('reading', { submittedAt: 'x' }), item('listening', { openedAt: 'x' }), item('writing')]
  assert.equal(nextItem(items), items[1])
  assert.deepEqual(items.map(itemState), ['done', 'started', 'new'])
})

test('members open and review on the ordinary pages', () => {
  assert.deepEqual(practiceRoute(item('writing', { taskType: 'task1' })), { name: 'Compose', query: { topicId: 'a', taskType: 'task1' } })
  assert.deepEqual(practiceRoute(item('listening')), { name: 'PracticeListening', params: { assetId: 'a' } })
  assert.equal(reviewRoute(item('reading', { submittedAt: 'x' })), null)
  assert.deepEqual(reviewRoute(item('reading', { attemptId: 't' })), { name: 'PracticeReadingReview', params: { assetId: 'a', sessionId: 't' } })
  assert.deepEqual(reviewRoute(item('writing', { attemptId: 't' })), { name: 'Result', params: { sessionId: 't' } })
})

test('the summary adds up each marked subject and keeps essay bands apart', () => {
  const summary = summarize([
    item('reading', { submittedAt: 'x', correctCount: 9, questionCount: 13 }),
    item('reading', { submittedAt: 'x', correctCount: 10, questionCount: 14 }),
    item('listening', { submittedAt: 'x' }),
    item('writing', { submittedAt: 'x', scoreValue: 6.5 }),
    item('writing', { submittedAt: 'x' })
  ])
  assert.deepEqual(summary.marked, [{ activity: 'reading', correct: 19, total: 27 }])
  assert.deepEqual(summary.essays.map(essay => essay.band), [6.5, null])
})

test('reordering, search and error wording', () => {
  assert.deepEqual(moveEntry([1, 2, 3], 2, -1), [1, 3, 2])
  assert.deepEqual(moveEntry([1, 2], 0, -1), [1, 2])
  assert.deepEqual(searchPapers([{ title: 'Bees' }, { title: 'Ants' }], ' bee '), [{ title: 'Bees' }])
  for (const code of ['practice_sets.title', 'practice_sets.closed', 'practice_sets.audio_missing', 'other']) {
    assert.ok(practiceSetMessages[errorKey(code)])
  }
})

test('a missing recording blocks unfinished members and sets, not submitted work', () => {
  assert.equal(needsRecording(item('listening', { audioMissing: true })), true)
  assert.equal(needsRecording(item('listening', { audioMissing: true, submittedAt: 'x' })), false)
  assert.equal(needsRecording(item('listening')), false)
  assert.deepEqual(
    [{ audioMissing: true }, { missing: true }, { missing: false, audioMissing: false }].map(isBlocked),
    [true, true, false]
  )
  for (const key of ['sets.audio-missing', 'sets.audio-help', 'sets.audio-help-run', errorKey('practice_sets.audio_missing')]) {
    const [zh, en] = practiceSetMessages[key]
    assert.ok(zh && en)
  }
})
