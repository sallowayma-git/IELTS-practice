#!/usr/bin/env node
// Wording under the band table: agreement, disagreement and a lone surviving
// sample must read differently, and legacy results show nothing.

import assert from 'node:assert/strict'
import {
  buildEvaluationView,
  describeScoreConfidence,
  resolveEvaluationConsumption
} from '../../../apps/writing-vue/src/utils/evaluation-result.js'

const bands = (overall) => ({ overall, taskResponse: overall, coherence: overall, lexical: overall, grammar: overall })

function confidenceOf(confidence) {
  return buildEvaluationView({
    score: bands(6.5),
    diagnosis: { confidence }
  }).scoreConfidence
}

const agreed = confidenceOf({ samples: 2, agreed: true, low: bands(6.5), high: bands(7) })
assert.equal(describeScoreConfidence(agreed), '2 次独立评分基本一致（总分区间 6.5–7.0）。')

const split = confidenceOf({ samples: 3, agreed: false, low: bands(5.5), high: bands(7) })
assert.match(describeScoreConfidence(split), /^独立评分出现分歧，已取 3 次评分的中位数（总分区间 5\.5–7\.0）/)

const single = confidenceOf({ samples: 1, agreed: false, low: bands(6), high: bands(6) })
const singleNote = describeScoreConfidence(single)
assert.match(singleNote, /只有 1 次评分成功，未能交叉核对/)
assert.doesNotMatch(singleNote, /分歧/)

assert.equal(confidenceOf(undefined), null)
assert.equal(describeScoreConfidence(null), '')

const v5Empty = resolveEvaluationConsumption({ schemaVersion: 5, status: 'queued' })
assert.equal(v5Empty.contract_version, 'v5')
const v5Feedback = {
  schemaVersion: 5,
  feedback: { strengths: 'Clear comparison.', overall: 'Older summary.' }
}
assert.equal(resolveEvaluationConsumption(v5Feedback).feedback, 'Clear comparison.')
assert.equal(
  resolveEvaluationConsumption(v5Feedback, { overall_feedback: 'Explicit summary.' }).feedback,
  'Explicit summary.'
)
const legacyFeedback = resolveEvaluationConsumption({
  schemaVersion: 4,
  feedback: { overall: 'Clear main trend.', sentences: [{ sentence: 'The rate rise.', kind: 'grammar' }] }
})
assert.equal(legacyFeedback.feedback, 'Clear main trend.')

const projected = buildEvaluationView({
  schemaVersion: 5,
  feedback: { annotations: [
    { quote: '😀bus', start: 4, end: 9, polarity: 'issue', kind: 'word_choice', fix: 'bus', note: '用词' },
    { quote: 'Good span', start: 20, end: 29, polarity: 'good', kind: 'collocation' },
    { quote: 'Wrong bounds', start: 30, end: 90, polarity: 'issue', kind: 'word_choice' }
  ] }
}, { essay: '    😀bus' }).sentences
assert.equal(projected.length, 1)
assert.equal(projected[0].original, '😀bus')
assert.equal(projected[0].errors[0].reason, '用词')
assert.deepEqual(projected[0].errors[0].range, { start: 0, end: 5, unit: 'utf16' })

const lexicalOnly = buildEvaluationView({
  schemaVersion: 5,
  status: 'completed',
  feedback: { strengths: 'The comparison is clear.' },
  degradation: { stage: 'finalizing', reason: 'Lexical timeout.', missing: ['lexical'] }
})
assert.equal(lexicalOnly.reviewDegraded, false)
assert.equal(lexicalOnly.reviewStatus.status, 'completed')
assert.equal(lexicalOnly.overallFeedback, 'The comparison is clear.')
assert.equal(buildEvaluationView({
  schemaVersion: 5,
  status: 'degraded',
  degradation: { stage: 'reviewing', reason: 'Both failed.', missing: ['feedback', 'lexical'] }
}).reviewDegraded, true)

console.log('scoreConfidence: ok')
