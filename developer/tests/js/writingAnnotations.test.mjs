import assert from 'node:assert/strict'
import { adaptWritingHistoryDetail, buildEvaluationView, normalizeAnnotations } from '../../../apps/writing-vue/src/utils/evaluation-result.js'
import { criterionForWritingIssue } from '../../../apps/writing-vue/src/modules/writing/criterion-map.js'

const essay = ' \r\n🧭 The rate rise.\r\n The rate rise.  '
const legacy = { schemaVersion: 4, feedback: { sentences: [
  { sentence: 'The rate rise.', kind: 'grammar', correction: 'The rate rises.' },
  { sentence: 'The rate rise.', kind: 'coherence', correction: 'The rate then rises.' },
  { sentence: 'Missing sentence.', kind: 'spelling' }
] } }
const detail = adaptWritingHistoryDetail({
  attempt: { id: 'attempt', contentText: essay },
  evaluation: legacy,
  chartFacts: 'Cars: 20%.',
  chartImage: 'a chart'
})
assert.equal(detail.contentText, essay)
assert.equal(detail.chartFacts, 'Cars: 20%.')
assert.equal(detail.chartImage, 'a chart')
assert.deepEqual(detail.annotations.map(item => item.kind), ['sentence_structure', 'linking'])
assert.deepEqual(detail.annotations.map(item => item.start), [6, 23])
assert.ok(detail.annotations.every(item => essay.slice(item.start, item.end) === item.quote))
assert.deepEqual(buildEvaluationView(detail.evaluation).annotations, detail.annotations)
assert.equal(buildEvaluationView(detail.evaluation).sentences.length, 2)

const explicitEmpty = { feedback: { annotations: [], sentences: legacy.feedback.sentences } }
assert.deepEqual(buildEvaluationView(explicitEmpty, { essay }).annotations, [])
assert.deepEqual(normalizeAnnotations([
  { quote: '\udded', start: 4, end: 5, kind: 'spelling', polarity: 'issue' },
  { quote: 'The rate rise.', start: 23, end: 36, kind: 'linking', polarity: 'issue' },
  { quote: 'The rate rise.', start: 6, end: 20, kind: 'word_choice', polarity: 'good' }
], essay).map(item => item.polarity), ['good'])
assert.equal(criterionForWritingIssue('spelling'), 'lexical')
assert.equal(criterionForWritingIssue('other'), null)
assert.equal(criterionForWritingIssue('constructor'), null)

const kindOnly = adaptWritingHistoryDetail({
  attempt: { id: 'legacy-kind-only', contentText: essay },
  evaluation: { result_json: JSON.stringify({ schemaVersion: 4, feedback: { sentences: [
    { sentence: 'The rate rise.', kind: 'observation' },
    { sentence: 'The rate rise.', kind: 'grammar' }
  ] } }) }
})
assert.equal(kindOnly.evaluation.schemaVersion, 4)
assert.deepEqual(kindOnly.annotations.map(({ kind, polarity, start }) => ({ kind, polarity, start })), [
  { kind: 'sentence_structure', polarity: 'issue', start: 23 }
])
assert.deepEqual(buildEvaluationView(kindOnly.evaluation).annotations, kindOnly.annotations)

const v5 = { schemaVersion: 5, feedback: { annotations: [
  { id: 1, quote: '🧭', start: 3, end: 5, kind: 'other', polarity: 'good' }
] } }
for (const evaluation of [{ result: v5 }, { result: '{malformed', result_json: JSON.stringify(v5) }]) {
  const adapted = adaptWritingHistoryDetail({ attempt: { contentText: essay }, evaluation })
  assert.deepEqual(adapted.annotations, v5.feedback.annotations)
  assert.deepEqual(buildEvaluationView(adapted.evaluation).annotations, v5.feedback.annotations)
}
