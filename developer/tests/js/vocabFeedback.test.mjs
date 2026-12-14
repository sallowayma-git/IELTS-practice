import assert from 'node:assert/strict'
import { test } from 'node:test'
import { scheduleLine, verdictLine } from '../../../apps/writing-vue/src/modules/vocabulary/vocabFeedback.js'

const review = intervalDays => ({ intervalDays })

test('the verdict names the grade and only explains a downgrade', () => {
  assert.equal(verdictLine({ grade: 'good', self: 'good', reasons: [] }, 0), '本次按认识计')
  assert.equal(verdictLine({ grade: 'hard', self: 'good', reasons: ['spelling'] }, 2), '自评认识，拼错 2 次，按模糊计')
  assert.equal(verdictLine({ grade: 'hard', self: 'easy', reasons: ['peek'] }, 0), '自评很熟，先看了释义，按模糊计')
  assert.equal(verdictLine({ grade: 'wrong', self: 'good', reasons: ['mistaken'] }, 0), '自评认识，标为记错，按不认识计')
  assert.equal(verdictLine({ grade: 'wrong', self: 'easy', reasons: ['peek', 'skip'] }, 0), '自评很熟，先看了释义，跳过了拼写，按不认识计')
})

test('the schedule line says how the interval moved, or that nothing changed today', () => {
  assert.equal(scheduleLine(review(8), review(3), true), '间隔由 8 天缩短到 3 天')
  assert.equal(scheduleLine(review(3), review(8), true), '间隔由 3 天延长到 8 天')
  assert.equal(scheduleLine(review(8), review(8), true), '间隔保持 8 天')
  assert.equal(scheduleLine(review(8), review(1), true), '明天再来')
  assert.equal(scheduleLine(null, review(2), true), '第一次学，2 天后复习')
  assert.equal(scheduleLine(null, review(1), true), '明天再来')
  assert.equal(scheduleLine(review(8), review(8), false), '今天已经记过，排期不变')
  assert.equal(scheduleLine(null, review(8), undefined), '第一次学，8 天后复习', 'an older client reply without the flag still schedules')
})
