import assert from 'node:assert/strict'
import {
  adaptWritingHistoryDetail,
  buildEvaluationView
} from '../../../apps/writing-vue/src/utils/evaluation-result.js'

for (const suggestApiKey of [undefined, false, true]) {
  const evaluation = {
    schemaVersion: 4,
    status: 'degraded',
    score: { overall: 6.5, taskResponse: 6.5 },
    degradation: { stage: 'reviewing', reason: 'review unavailable', suggestApiKey }
  }
  const history = adaptWritingHistoryDetail({
    attempt: { id: 'attempt', contentText: 'Essay text', scoreValue: 6.5 },
    evaluation: { result: evaluation }
  })
  const view = buildEvaluationView(history.evaluation)
  assert.equal(view.score.total_score, 6.5)
  assert.equal(view.reviewDegraded, true)
  assert.equal(view.reviewSuggestApiKey, suggestApiKey === true)
}
