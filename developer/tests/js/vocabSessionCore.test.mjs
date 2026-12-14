import assert from 'node:assert/strict'
import { test } from 'node:test'
import {
  BATCH_SIZE,
  GRADE,
  MAX_INTRA_CYCLES,
  batchProgress,
  buildQueue,
  createSession,
  markMistaken,
  nextBatch,
  rateRecall,
  restoreSession,
  serializeSession,
  skip,
  submitSpelling
} from '../../../apps/writing-vue/src/modules/vocabulary/vocabSessionCore.js'

const NOW = Date.parse('2026-11-14T12:00:00.000Z')
const DAY = 24 * 60 * 60 * 1000

function iso(ms) {
  return new Date(ms).toISOString()
}

// A word that was never reviewed has no review at all.
function reviewState({ dueAt = null, lastReviewedAt = null } = {}) {
  if (dueAt === null && lastReviewedAt === null) return null
  return {
    stability: 5,
    difficulty: 5,
    intervalDays: 1,
    dueAt: dueAt === null ? null : iso(dueAt),
    lastReviewedAt: lastReviewedAt === null ? null : iso(lastReviewedAt),
    lastGrade: 2,
    correctCount: 0,
    lapses: 0
  }
}

function word(id, term, state = {}) {
  return {
    id,
    term,
    normalizedTerm: term.toLowerCase(),
    tags: [],
    createdAt: iso(NOW - DAY),
    updatedAt: iso(NOW - DAY),
    review: reviewState(state)
  }
}

function fresh(id, term = id) {
  return word(id, term)
}

function dueWord(id, dueAtMs, term = id) {
  return word(id, term, { dueAt: dueAtMs, lastReviewedAt: dueAtMs - DAY })
}

function resultOf(session) {
  const { id, grade, needsReview, requeued, cycleType, intraGrades } = session.lastResult
  return { id, grade, needsReview, requeued, cycleType, intraGrades }
}

function answerCorrectly(session, rating = 'easy') {
  const recalled = rateRecall(session, rating)
  return submitSpelling(recalled, recalled.current.term)
}

test('an imported due date without a last-review timestamp queues the word only once', () => {
  const item = word('imported', 'apple', { dueAt: NOW - DAY })
  const session = createSession([item], { now: NOW })
  assert.equal(session.dueTotal, 1)
  assert.equal(session.freshTotal, 0)
  assert.deepEqual(session.batch, [item])
})

test('constants expose the batch size and the numeric backend ratings', () => {
  assert.equal(BATCH_SIZE, 24)
  assert.deepEqual(GRADE, { wrong: 0, hard: 1, good: 2, easy: 3 })
  assert.ok(Object.isFrozen(GRADE))
})

test('30 due + 10 fresh: the batch is 24 due words and the rest stay in backlog', () => {
  const dueWords = Array.from({ length: 30 }, (_, index) => dueWord(`d${index}`, NOW - (30 - index) * 60_000))
  const freshWords = Array.from({ length: 10 }, (_, index) => fresh(`f${index}`))
  const items = [...dueWords].reverse().concat(freshWords)

  const queue = buildQueue(items, NOW)
  assert.equal(queue.due.length, 30)
  assert.equal(queue.fresh.length, 10)
  assert.equal(queue.backlog.length, 40)
  assert.deepEqual(queue.due.map((item) => item.id), dueWords.map((item) => item.id))
  assert.deepEqual(queue.fresh.map((item) => item.id), freshWords.map((item) => item.id))

  const session = createSession(items, { now: NOW })
  assert.equal(session.batch.length, BATCH_SIZE)
  assert.deepEqual(session.batch.map((item) => item.id), dueWords.slice(0, BATCH_SIZE).map((item) => item.id))
  assert.deepEqual(
    session.backlog.map((item) => item.id),
    dueWords.slice(BATCH_SIZE).map((item) => item.id).concat(freshWords.map((item) => item.id))
  )
  assert.equal(session.dueTotal, 30)
  assert.equal(session.freshTotal, 10)
  assert.equal(session.current.id, 'd0')
  assert.equal(session.stage, 'recall')
})

test('due order is dueAt ascending with input order breaking ties; unparseable or future due dates are queued nowhere', () => {
  const first = dueWord('a', NOW - 5_000)
  const second = dueWord('b', NOW - 5_000)
  const earliest = dueWord('c', NOW - 9_000)
  const future = dueWord('future', NOW + 5_000)
  const invalid = word('invalid', 'invalid', { lastReviewedAt: NOW - DAY })
  invalid.review.dueAt = 'not-a-date'

  const queue = buildQueue([first, second, earliest, future, invalid], NOW)
  assert.deepEqual(queue.due.map((item) => item.id), ['c', 'a', 'b'])
  assert.deepEqual(queue.fresh.map((item) => item.id), [])
  assert.deepEqual(queue.backlog.map((item) => item.id), ['c', 'a', 'b'])
})

test('20 due + 10 fresh: a batch fills with every due word and then fresh words', () => {
  const dueWords = Array.from({ length: 20 }, (_, index) => dueWord(`d${index}`, NOW - (20 - index) * 60_000))
  const freshWords = Array.from({ length: 10 }, (_, index) => fresh(`f${index}`))

  const session = createSession([...dueWords, ...freshWords], { now: NOW })
  assert.equal(session.batch.length, BATCH_SIZE)
  assert.deepEqual(session.batch.slice(0, 20).map((item) => item.id), dueWords.map((item) => item.id))
  assert.deepEqual(session.batch.slice(20).map((item) => item.id), freshWords.slice(0, 4).map((item) => item.id))
  assert.deepEqual(session.backlog.map((item) => item.id), freshWords.slice(4).map((item) => item.id))
})

test('good and hard defer persistence until a later easy verification', () => {
  const original = fresh('w1', 'Abandon')
  let session = createSession([original], { now: NOW })

  session = answerCorrectly(session, 'good')
  assert.deepEqual(resultOf(session), {
    id: 'w1', grade: 'good', needsReview: false, requeued: true, cycleType: 'normal', intraGrades: []
  })
  assert.notEqual(session.current, original)
  assert.equal(original.requeued, undefined, 'the source item is never mutated')
  assert.equal(session.current.requeued, true)
  assert.equal(session.stats.good, 0)

  session = answerCorrectly(session, 'hard')
  assert.equal(session.lastResult.needsReview, false)
  session = answerCorrectly(session, 'easy')
  assert.equal(session.lastResult.cycleType, 'easy_verification')
  assert.equal(session.lastResult.needsReview, false)
  session = answerCorrectly(session, 'easy')
  assert.deepEqual(resultOf(session), {
    id: 'w1', grade: 'easy', needsReview: true, requeued: false, cycleType: null, intraGrades: [2, 1, 3]
  })
  assert.equal(session.stage, 'complete')
  assert.deepEqual(session.stats, { wrong: 0, hard: 0, good: 1, easy: 0 }, 'round statistics follow the first answer')
})

test('intra spacing samples both ends of the 3–8 and 20–30 ranges', () => {
  const items = [fresh('first'), ...Array.from({ length: 34 }, (_, i) => fresh(`other-${i}`))]
  for (const [random, warmupGap, verificationGap] of [[0, 3, 20], [0.999, 8, 30]]) {
    const session = createSession(items, { now: NOW, batchSize: 35, random: () => random })
    const after = answerCorrectly(session, 'hard')
    assert.equal(after.batch.findIndex(item => item.id === 'first'), warmupGap)
    assert.equal(after.batchCompleted, 0)

    const repeated = { ...after, current: after.batch[warmupGap],
      batch: [after.batch[warmupGap], ...items.slice(1)] }
    const verify = answerCorrectly(repeated, 'easy')
    assert.equal(verify.batch.findIndex(item => item.id === 'first'), verificationGap)
  }
})

test('a failed verification restarts the normal loop and retains the wrong rating', () => {
  let session = createSession([fresh('w1', 'abandon')], { now: NOW })
  session = answerCorrectly(session, 'hard')
  session = answerCorrectly(session, 'easy')
  assert.equal(session.lastResult.cycleType, 'easy_verification')

  session = skip(session)
  assert.equal(session.lastResult.cycleType, 'normal')
  assert.equal(session.lastResult.intraCycles, 1)
  assert.equal(session.lastResult.needsReview, false)
  session = answerCorrectly(session, 'easy')
  session = answerCorrectly(session, 'easy')
  assert.deepEqual(session.lastResult.intraGrades, [1, 3, 0, 3])
})

test('a word that was never reviewed has no review and is the only kind that counts as new', () => {
  const unseen = fresh('w1', 'abandon')
  assert.equal(unseen.review, null)
  const scheduled = word('w2', 'beta', { dueAt: NOW + DAY, lastReviewedAt: NOW - DAY })
  const queue = buildQueue([unseen, scheduled], NOW)
  assert.deepEqual(queue.due, [])
  assert.deepEqual(queue.fresh.map(item => item.id), ['w1'])
  assert.deepEqual(queue.backlog.map(item => item.id), ['w1'])
})

test('a new word graded easy is not requeued in the session', () => {
  const session = createSession([fresh('w1', 'Abandon')], { now: NOW })
  const done = answerCorrectly(session, 'easy')

  assert.deepEqual(resultOf(done), { id: 'w1', grade: 'easy', needsReview: true, requeued: false, cycleType: null, intraGrades: [] })
  assert.equal(done.stage, 'complete')
  assert.deepEqual(done.stats, { wrong: 0, hard: 0, good: 0, easy: 1 })
})

test('a word first answered not known is retested up to the limit and counted by that first answer', () => {
  let session = createSession([fresh('w1', 'abandon')], { now: NOW })
  session = answerCorrectly(session, 'wrong')
  let answers = 1
  while (session.stage !== 'complete') {
    session = answerCorrectly(session, 'good')
    answers += 1
  }
  assert.equal(answers, MAX_INTRA_CYCLES)
  assert.deepEqual(session.stats, { wrong: 1, hard: 0, good: 0, easy: 0 })
  assert.equal(session.lastResult.intraGrades.length, MAX_INTRA_CYCLES - 1)
})

test('one spelling miss after an easy recall becomes good', () => {
  const recalled = rateRecall(createSession([fresh('w1', 'abandon')], { now: NOW }), 'easy')
  const missed = submitSpelling(recalled, 'abandonn')
  assert.equal(missed.stage, 'spelling')
  assert.equal(missed.spellingMisses, 1)
  assert.equal(missed.current.id, 'w1')

  const done = submitSpelling(missed, '  ABANDON ')
  assert.equal(done.lastResult.grade, 'good')
})

test('two spelling misses become hard', () => {
  let session = rateRecall(createSession([fresh('w1', 'abandon')], { now: NOW }), 'good')
  session = submitSpelling(session, 'abandonn')
  session = submitSpelling(session, 'abandom')
  assert.equal(session.stage, 'spelling')
  assert.equal(session.spellingMisses, 2)

  session = submitSpelling(session, 'abandon')
  assert.equal(session.lastResult.grade, 'hard')
})

test('three spelling misses end the attempt as wrong and bring the word back for a retest', () => {
  let session = rateRecall(createSession([fresh('w1', 'abandon')], { now: NOW }), 'good')
  session = submitSpelling(session, 'a')
  assert.equal(session.stage, 'spelling')
  session = submitSpelling(session, 'b')
  assert.equal(session.stage, 'spelling')
  session = submitSpelling(session, 'c')

  assert.equal(session.lastResult.grade, 'wrong')
  assert.equal(session.lastResult.needsReview, false)
  assert.equal(session.lastResult.requeued, true)
  assert.equal(session.stage, 'recall')
})

test('skip counts as wrong from either stage and the word still gets its retest', () => {
  const fromRecall = skip(createSession([fresh('w1', 'abandon')], { now: NOW }))
  assert.deepEqual(resultOf(fromRecall), { id: 'w1', grade: 'wrong', needsReview: false, requeued: true, cycleType: 'normal', intraGrades: [] })

  const recalled = rateRecall(createSession([fresh('w2', 'beta')], { now: NOW }), 'good')
  const fromSpelling = skip(recalled)
  assert.equal(fromSpelling.lastResult.grade, 'wrong')
  assert.equal(fromSpelling.stage, 'recall')
})

test('the final grade is the lowest of the self rating and every piece of evidence', () => {
  const cases = [
    // [self, peeked, misses, skipped, mistaken, expected grade, expected reasons]
    ['easy', false, 0, false, false, 'easy', []],
    ['easy', true, 0, false, false, 'hard', ['peek']],
    ['good', true, 0, false, false, 'hard', ['peek']],
    ['hard', true, 0, false, false, 'hard', []],
    ['easy', false, 1, false, false, 'good', ['spelling']],
    ['good', false, 1, false, false, 'good', []],
    ['easy', false, 2, false, false, 'hard', ['spelling']],
    ['easy', false, 3, false, false, 'wrong', ['spelling']],
    ['good', false, 0, false, true, 'wrong', ['mistaken']],
    ['wrong', false, 0, false, true, 'wrong', []],
    ['easy', true, 2, true, true, 'wrong', ['peek', 'spelling', 'skip', 'mistaken']]
  ]
  for (const [self, peeked, misses, skipped, mistaken, grade, reasons] of cases) {
    const session = { ...rateRecall(createSession([fresh('w1', 'abandon')], { now: NOW }), self, { peeked }), spellingMisses: misses }
    const marked = mistaken ? markMistaken(session) : session
    const done = skipped ? skip(marked) : submitSpelling(marked, 'abandon')
    const label = JSON.stringify([self, peeked, misses, skipped, mistaken])
    assert.equal(done.lastResult.grade, grade, label)
    assert.deepEqual(done.lastResult.reasons, reasons, label)
    assert.equal(done.lastResult.self, self, label)
  }
})

test('every first answer except a clean easy one is retested, including not known', () => {
  for (const [self, retest] of [['easy', false], ['good', true], ['hard', true], ['wrong', true]]) {
    const done = answerCorrectly(createSession([fresh('w1', 'abandon')], { now: NOW }), self)
    assert.equal(done.lastResult.first, true, self)
    assert.equal(done.lastResult.needsReview, !retest, self)
    assert.equal(done.lastResult.cycleType, retest ? 'normal' : null, self)
  }
  const retest = answerCorrectly(answerCorrectly(createSession([fresh('w1', 'abandon')], { now: NOW }), 'wrong'), 'easy')
  assert.equal(retest.lastResult.first, false)
  assert.equal(retest.lastResult.previousCycleType, 'normal')
  assert.equal(retest.lastResult.cycleType, 'easy_verification')
})

test('misremembering and peeking only apply to the word being answered', () => {
  const recalled = rateRecall(createSession([fresh('a', 'alpha'), fresh('b', 'beta')], { now: NOW }), 'easy', { peeked: true })
  assert.equal(recalled.peeked, true)
  const marked = markMistaken(recalled)
  assert.equal(marked.mistaken, true)
  assert.equal(recalled.mistaken, false, 'the earlier state is never mutated')
  const next = submitSpelling(marked, 'alpha')
  assert.equal(next.peeked, false)
  assert.equal(next.mistaken, false)
  assert.throws(() => markMistaken(createSession([fresh('a')], { now: NOW })), /requires stage "spelling"/)
})

test('invalid ratings and wrong stages throw programmer errors', () => {
  const session = createSession([fresh('w1')], { now: NOW })
  assert.throws(() => rateRecall(session, 'perfect'), /invalid vocabulary rating/)
  assert.throws(() => rateRecall(session, 2), /invalid vocabulary rating/)
  assert.throws(() => rateRecall({ ...session, stage: 'complete' }, 'good'), /requires stage "recall"/)
  assert.throws(() => submitSpelling(session, 'w1'), /requires stage "spelling"/)
  assert.throws(() => skip({ ...session, stage: 'complete', current: null }), /requires a current word/)
})

test('backend review is requested exactly once per item, after any in-session retest', () => {
  let session = createSession([fresh('a', 'alpha'), fresh('b', 'beta')], { now: NOW })
  const results = []

  while (session.stage !== 'complete') {
    if (session.stage === 'recall') {
      session = rateRecall(session, 'good')
    } else {
      session = submitSpelling(session, session.current.term)
      results.push(session.lastResult)
    }
  }

  assert.equal(results.length, 2 * MAX_INTRA_CYCLES)
  assert.ok(results.slice(0, -2).every((result) => result.requeued && !result.needsReview))
  assert.ok(results.slice(-2).every((result) => result.intraGrades.length === MAX_INTRA_CYCLES - 1))
  const reviewed = {}
  for (const result of results) {
    if (result.needsReview) reviewed[result.id] = (reviewed[result.id] || 0) + 1
  }
  assert.deepEqual(reviewed, { a: 1, b: 1 })
  assert.deepEqual(session.stats, { wrong: 0, hard: 0, good: 2, easy: 0 })
})

test('stage transitions pull the next batch from the backlog and end in complete', () => {
  let session = createSession([fresh('a'), fresh('b'), fresh('c')], { now: NOW, batchSize: 2 })
  assert.deepEqual(session.batch.map((item) => item.id), ['a', 'b'])
  assert.deepEqual(session.backlog.map((item) => item.id), ['c'])

  session = answerCorrectly(session, 'easy')
  assert.equal(session.stage, 'recall')
  assert.equal(session.current.id, 'b')
  assert.deepEqual(session.batch.map((item) => item.id), ['b'])

  session = answerCorrectly(session, 'easy')
  assert.equal(session.stage, 'recall')
  assert.equal(session.current.id, 'c')
  assert.deepEqual(session.batch.map((item) => item.id), ['c'])
  assert.deepEqual(session.backlog, [])

  session = answerCorrectly(session, 'easy')
  assert.equal(session.stage, 'complete')
  assert.equal(session.current, null)
  assert.deepEqual(session.batch, [])
  assert.deepEqual(session.backlog, [])

  let defaultBatch = createSession(
    Array.from({ length: 26 }, (_, index) => fresh(`w${index}`)),
    { now: NOW, newLimit: 26 }
  )
  for (let index = 0; index < BATCH_SIZE; index += 1) defaultBatch = answerCorrectly(defaultBatch, 'easy')
  assert.equal(defaultBatch.stage, 'recall')
  assert.equal(defaultBatch.batch.length, 2)
  assert.equal(defaultBatch.backlog.length, 0)
})

test('buildQueue, createSession and every transition leave inputs and sessions untouched', () => {
  const due = dueWord('due', NOW - DAY)
  const newWord = fresh('new', 'New')
  const items = [due, newWord]
  const queue = buildQueue(items, NOW)
  assert.deepEqual(items, [due, newWord])
  assert.deepEqual(queue.backlog.map((item) => item.id), ['due', 'new'])

  Object.freeze(due.review)
  Object.freeze(due)
  Object.freeze(newWord.review)
  Object.freeze(newWord)
  Object.freeze(items)

  let session = createSession(items, { now: NOW, batchSize: 1 })
  const initial = structuredClone(session)
  assert.equal(session.current.id, 'due')

  const recalled = rateRecall(session, 'easy')
  assert.deepEqual(session, initial)
  const missed = submitSpelling(recalled, 'wrong')
  assert.deepEqual(session, initial)
  assert.equal(missed.stage, 'spelling')
  assert.equal(missed.spellingMisses, 1)
  assert.deepEqual(session, initial)

  session = submitSpelling(missed, 'due')
  assert.equal(session.current.id, 'due')
  session = answerCorrectly(session, 'easy')
  session = answerCorrectly(session, 'easy')
  assert.equal(session.current.id, 'new')
  assert.deepEqual(session.stats, { wrong: 0, hard: 0, good: 1, easy: 0 })
  assert.equal(due.requeued, undefined)
  assert.equal(due.grade, undefined)
  assert.equal(newWord.requeued, undefined)

  const goodPass = answerCorrectly(session, 'good')
  assert.equal(goodPass.current.requeued, true)
  assert.equal(newWord.requeued, undefined)
  assert.equal(newWord.needsReview, undefined)
  assert.deepEqual(items, [due, newWord])
  assert.equal(items.length, 2)
})

test('limits apply only to a session and a batch can pause before moving on', () => {
  const items = [dueWord('d', NOW - DAY), fresh('a'), fresh('b'), fresh('c')]
  assert.equal(buildQueue(items, NOW).backlog.length, 4)
  let session = createSession(items, {
    now: NOW, reviewLimit: 2, newLimit: 1, batchSize: 1, pauseBetweenBatches: true
  })
  assert.equal(session.dueTotal, 1)
  assert.equal(session.freshTotal, 1)
  session = answerCorrectly(session)
  assert.equal(session.stage, 'batch-finished')
  assert.equal(session.batchCompleted, 1)
  assert.equal(session.current, null)
  session = nextBatch(session)
  assert.equal(session.current.id, 'a')
  assert.equal(session.batchNumber, 2)
  assert.equal(session.batchCompleted, 0)
  assert.equal(answerCorrectly(session).stage, 'complete')
})

test('daily new target is used by new-only review and as a fallback when due fills the review limit', () => {
  const words = [dueWord('d', NOW - DAY), fresh('a'), fresh('b'), fresh('c')]
  const normal = createSession(words, { now: NOW, reviewLimit: 1, newLimit: 2 })
  assert.deepEqual(normal.batch.map(item => item.id), ['d', 'a', 'b'])
  const onlyNew = createSession(words, { now: NOW, preferNew: true, newLimit: 2 })
  assert.deepEqual(onlyNew.batch.map(item => item.id), ['a', 'b'])
  assert.equal(onlyNew.duePending, 1)
  const defaultWhenZero = createSession(words, { now: NOW, preferNew: true, newLimit: 0 })
  assert.equal(defaultWhenZero.freshTotal, 3)
})

test('an edited batch size applies to the next batch and preserves completed work', () => {
  const active = createSession(['a', 'b', 'c', 'd'].map(id => fresh(id)), { now: NOW, batchSize: 1, pauseBetweenBatches: true })
  assert.equal(nextBatch(active, 2), active)
  const finished = answerCorrectly(active)
  const next = nextBatch(finished, 2)
  assert.equal(next.batchSize, 2)
  assert.deepEqual(next.batch.map(item => item.id), ['b', 'c'])
  assert.deepEqual(next.backlog.map(item => item.id), ['d'])
  assert.equal(next.stats, finished.stats)
})

function roundTrip(session, items, options) {
  return restoreSession(JSON.parse(JSON.stringify(serializeSession(session))), items, options)
}

test('serialize then restore keeps batch order, retest fields and progress sets', () => {
  const items = ['a', 'b', 'c', 'd'].map(id => fresh(id))
  let session = createSession(items, { now: NOW, batchSize: 3, random: () => 0, pauseBetweenBatches: true })
  session = answerCorrectly(session, 'easy')
  session = answerCorrectly(session, 'good')

  const snapshot = serializeSession(session)
  assert.equal(snapshot.version, 1)
  assert.deepEqual(snapshot.batch.map(entry => entry.id), session.batch.map(item => item.id))
  assert.deepEqual(snapshot.backlog, ['d'])
  assert.ok(snapshot.batch.every(entry => Object.keys(entry).sort().join() ===
    'cycleType,id,intraCycles,intraGrades,requeued'), 'ids and retest fields only')

  const restored = roundTrip(session, items, { pauseBetweenBatches: true })
  assert.deepEqual(restored.batch.map(item => item.id), session.batch.map(item => item.id))
  assert.deepEqual(restored.backlog.map(item => item.id), ['d'])
  const retest = restored.batch.find(item => item.id === 'b')
  assert.equal(retest.requeued, true)
  assert.equal(retest.cycleType, 'normal')
  assert.equal(retest.intraCycles, 1)
  assert.deepEqual(retest.intraGrades, [2])
  assert.equal(restored.batchNumber, session.batchNumber)
  assert.equal(restored.batchTotal, 3)
  assert.equal(restored.batchCompleted, 1)
  assert.deepEqual(restored.completedIds, ['a'])
  assert.deepEqual(restored.batchIds, ['a', 'b', 'c'])
  assert.deepEqual(restored.stats, session.stats)
  assert.equal(restored.stage, 'recall')
  assert.equal(restored.current.id, restored.batch[0].id)
  assert.equal(restored.pauseBetweenBatches, true)
})

test('a snapshot saved before the schedule change still restores its round', () => {
  const items = ['a', 'b'].map(id => fresh(id))
  const session = createSession(items, { now: NOW, batchSize: 2, random: () => 0, pauseBetweenBatches: true })
  const snapshot = JSON.parse(JSON.stringify(serializeSession(answerCorrectly(session, 'good'))))
  for (const entry of snapshot.batch) entry.provisionalEase = 2.5
  const restored = restoreSession(snapshot, items, { pauseBetweenBatches: true })
  assert.deepEqual(restored.batch.map(item => item.id), ['b', 'a'])
  const retest = restored.batch.find(item => item.id === 'a')
  assert.deepEqual([retest.cycleType, retest.intraCycles, retest.intraGrades], ['normal', 1, [2]])
  assert.equal(Object.hasOwn(retest, 'provisionalEase'), false)
})

test('restore drops half-finished spelling state and filters ids that no longer exist', () => {
  const items = ['a', 'b', 'c'].map(id => fresh(id))
  const session = rateRecall(createSession(items, { now: NOW, batchSize: 2 }), 'good')
  assert.equal(session.stage, 'spelling')

  const restored = roundTrip(session, items.filter(item => item.id !== 'b'))
  assert.equal(restored.stage, 'recall')
  assert.equal(restored.recognition, null)
  assert.equal(restored.spellingMisses, 0)
  assert.deepEqual(restored.batch.map(item => item.id), ['a'])
  assert.deepEqual(restored.backlog.map(item => item.id), ['c'])
  assert.deepEqual(restored.batchIds, ['a'])
  assert.equal(restored.batchTotal, 1)
})

test('restore returns null for an empty queue, a bad version or no snapshot', () => {
  const items = [fresh('a')]
  const done = answerCorrectly(createSession(items, { now: NOW }), 'easy')
  assert.equal(done.stage, 'complete')
  assert.equal(roundTrip(done, items), null)
  assert.equal(roundTrip(createSession(items, { now: NOW }), []), null)
  assert.equal(restoreSession({ ...serializeSession(createSession(items, { now: NOW })), version: 2 }, items), null)
  assert.equal(restoreSession(null, items), null)
})

test('a finished round with a pending answer restores the summary instead of another queue', () => {
  const items = [fresh('a')]
  const finished = answerCorrectly(createSession(items, { now: NOW, sessionId: 'round-1' }), 'easy')
  const snapshot = { ...serializeSession(finished), pending: [{ itemId: 'a', requestId: 'final-answer' }] }

  const recovered = restoreSession(snapshot, items, { pauseBetweenBatches: true })
  assert.equal(recovered.stage, 'complete')
  assert.equal(recovered.current, null)
  assert.equal(recovered.sessionId, 'round-1')
  assert.deepEqual(recovered.stats, finished.stats)
  assert.deepEqual(recovered.completedIds, ['a'])
  assert.deepEqual(batchProgress(recovered), { total: 1, done: 1, retesting: 0, untouched: 0 })
  assert.equal(restoreSession({ ...snapshot, pending: [] }, items), null)
})

test('restore with an empty batch and a backlog resumes at batch-finished', () => {
  const items = ['a', 'b'].map(id => fresh(id))
  const finished = answerCorrectly(createSession(items, { now: NOW, batchSize: 1, pauseBetweenBatches: true }))
  assert.equal(finished.stage, 'batch-finished')

  const restored = roundTrip(finished, items, { pauseBetweenBatches: true })
  assert.equal(restored.stage, 'batch-finished')
  assert.equal(restored.current, null)
  assert.deepEqual(restored.backlog.map(item => item.id), ['b'])
  const next = nextBatch(restored)
  assert.equal(next.current.id, 'b')
  assert.equal(next.batchNumber, 2)
  assert.deepEqual(next.completedIds, [])
})

test('batch progress counts done, retesting and untouched across a requeue and a completion', () => {
  const items = ['a', 'b', 'c'].map(id => fresh(id))
  let session = createSession(items, { now: NOW, random: () => 0 })
  assert.deepEqual(batchProgress(session), { total: 3, done: 0, retesting: 0, untouched: 3 })

  session = answerCorrectly(session, 'good')
  assert.deepEqual(batchProgress(session), { total: 3, done: 0, retesting: 1, untouched: 2 })

  session = answerCorrectly(session, 'easy')
  assert.deepEqual(batchProgress(session), { total: 3, done: 1, retesting: 1, untouched: 1 })
  assert.equal(session.batchCompleted, 1)

  const restored = roundTrip(session, items)
  assert.deepEqual(batchProgress(restored), batchProgress(session))
})

test('sessionId survives serialize, restore and nextBatch', () => {
  const items = ['a', 'b', 'c'].map(id => fresh(id))
  const session = createSession(items, { now: NOW, batchSize: 1, pauseBetweenBatches: true, sessionId: 'session-1' })
  assert.equal(session.sessionId, 'session-1')
  assert.equal(serializeSession(session).sessionId, 'session-1')
  assert.equal(roundTrip(session, items).sessionId, 'session-1')

  const finished = answerCorrectly(session, 'easy')
  assert.equal(finished.stage, 'batch-finished')
  assert.equal(nextBatch(finished).sessionId, 'session-1')
  assert.equal(createSession(items, { now: NOW }).sessionId, null)
})
