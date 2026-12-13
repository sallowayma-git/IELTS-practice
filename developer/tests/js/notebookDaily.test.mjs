import test from 'node:test'
import assert from 'node:assert/strict'
import { buildNotebookEntry, isPracticed } from '../../../apps/writing-vue/src/modules/notebook/compose.js'
import { dailyChart, dailyFindingText, dailyNextStep } from '../../../apps/writing-vue/src/modules/notebook/daily.js'

const day = '2026-11-29'
const questions = (day, correct, total, unanswered = 0) => ({
  day, label: '阅读材料', result: { kind: 'questions', correct, total, unanswered }
})
const reading = {
  activity: 'reading', route: 'previous', count: 1, focusLabel: 'P2',
  points: [questions('2026-11-26', 3, 6), questions(day, 5, 6, 2)],
  recovered: 0, nextStep: { kind: 'questionType', value: 'tfng' }
}

test('uses the host selection and actual dates and preserves unanswered counts', () => {
  const review = { version: 1, findings: [reading, { activity: 'listening' }, { activity: 'writing' }] }
  const journal = { journalDate: day, facts: { dailyReview: review, attemptsCount: 99 } }
  const entry = buildNotebookEntry(journal)
  assert.equal(isPracticed(journal), true)
  assert.equal(entry.dailyReview, review)
  assert.deepEqual(entry.summaryLines, [])
  assert.deepEqual(entry.observations, [])
  assert.match(dailyFindingText(reading), /11 月 26 日/)
  assert.deepEqual(dailyChart(reading).rows.map(row => row.text), ['3 / 6', '5 / 6 · 2 题未答'])
  assert.match(dailyNextStep(reading), /判断题/)
})

test('AI reflection stays separate from the original findings', () => {
  const dailyReview = { version: 1, findings: [reading] }
  const journal = { journalDate: day, facts: { dailyReview } }
  assert.equal(buildNotebookEntry(journal).reflection, '')
  const entry = buildNotebookEntry({ ...journal, renderedMarkdown: '  先定位原文。  ' })
  assert.equal(entry.reflection, '先定位原文。')
  assert.equal(entry.dailyReview, dailyReview)
})

test('one question does not render a chart, and a draft is not a practice day', () => {
  const one = { ...reading, route: 'record', points: [questions(day, 1, 1)] }
  assert.equal(dailyChart(one), null)
  assert.match(dailyFindingText(one), /1 \/ 1/)
  const empty = { journalDate: day, facts: { dailyReview: { version: 1, findings: [] }, attemptsCount: 1 } }
  assert.equal(isPracticed(empty), false)
  assert.match(buildNotebookEntry(empty).title, /还没有练习/)
})

test('similar Band scores are reported as close and keep their separate points', () => {
  const writing = {
    activity: 'writing', route: 'today', count: 2, focusLabel: 'Task 2', recovered: 0,
    points: [6.5, 6.75].map(value => ({ day, result: { kind: 'band', value } }))
  }
  assert.match(dailyFindingText(writing), /评分接近/)
  assert.deepEqual(dailyChart(writing).rows.map(row => row.text), ['Band 6.5', 'Band 6.75'])
})
