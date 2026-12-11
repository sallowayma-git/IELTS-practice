import assert from 'node:assert/strict'
import { test } from 'node:test'

const view = await import(new URL('../../../apps/writing-vue/src/modules/vocabulary/dictation-stats/statsView.js', import.meta.url))
const { dictationStatsMessages } = await import(new URL('../../../apps/writing-vue/src/i18n/messages/dictation-stats.js', import.meta.url))

const TODAY = '2026-12-10'
const dto = {
  today: { learned: 5, reviewed: 3, answers: 8, correct: 6, minutes: 12 },
  totals: { learned: 120, minutes: 340, openMistakes: 4, known: 9 },
  daily: [
    { date: '2026-12-09', learned: 1, reviewed: 2, answers: 3, correct: 2, minutes: 4 },
    { date: '2026-12-10', learned: 5, reviewed: 3, answers: 8, correct: 6, minutes: 12 }
  ],
  due: [{ date: '2026-12-08', count: 2 }, { date: '2026-12-10', count: 3 }, { date: '2026-12-12', count: 7 }],
  byMode: [{ practiceMode: 'recall', answers: 3, correct: 1 }]
}

test('relative day labels', () => {
  const key = d => view.relativeDayLabel(d, TODAY)
  assert.equal(key('2026-12-10').key, 'dictation-stats.day-today')
  assert.equal(key('2026-12-09').key, 'dictation-stats.day-yesterday')
  assert.equal(key('2026-12-08').key, 'dictation-stats.day-before-yesterday')
  assert.equal(key('2026-12-11').key, 'dictation-stats.day-tomorrow')
  assert.equal(key('2026-12-12').key, 'dictation-stats.day-after-tomorrow')
  assert.deepEqual(key('2026-12-13'), { key: 'dictation-stats.day-in', text: '', n: 3 })
  assert.deepEqual(key('2026-12-01'), { key: null, text: '12-01' })
})

test('learning series appends future due and stacks today due (overdue included)', () => {
  const bars = view.buildLearningSeries(dto, TODAY)
  assert.equal(bars.length, 5)
  const today = bars[1]
  assert.deepEqual([today.learned, today.reviewed, today.due, today.total], [5, 3, 5, 13])
  assert.deepEqual(bars.slice(2).map(b => [b.date, b.due, b.future]), [
    ['2026-12-11', 0, true], ['2026-12-12', 7, true], ['2026-12-13', 0, true]
  ])
  assert.equal(view.todayDue(dto, TODAY), 5)
})

test('accuracy, modes, kpis, empty', () => {
  assert.equal(view.accuracyPercent(2, 3), 67)
  assert.equal(view.accuracyPercent(0, 0), 0)
  const modes = view.buildModeRows(dto)
  assert.deepEqual(modes.map(m => m.mode), ['dictation', 'recall', 'listen_choice', 'word_choice'])
  assert.equal(modes[1].accuracy, 33)
  assert.equal(view.buildKpis(dto).todayWords, 8)
  assert.equal(view.buildKpis(dto).todayAccuracy, 75)
  assert.equal(view.isEmptyStats(dto), false)
  assert.equal(view.isEmptyStats({ today: {}, totals: {}, daily: [{ date: TODAY, answers: 0 }], due: [], byMode: [] }), true)
  assert.equal(view.isEmptyStats(null), true)
})

test('niceScale and range', () => {
  assert.deepEqual(view.niceScale(0).ticks, [0, 1])
  const s = view.niceScale(13)
  assert.ok(s.max >= 13 && s.ticks.length <= 6)
  assert.deepEqual(view.niceScale(87).ticks, [0, 25, 50, 75, 100])
  assert.ok(view.niceScale(10).ticks.every(Number.isInteger))
  assert.equal(view.normalizeRange('14'), 14)
  assert.equal(view.normalizeRange(5), 7)
})

test('messages are zh/en pairs under the prefix', () => {
  for (const [key, pair] of Object.entries(dictationStatsMessages)) {
    assert.ok(key.startsWith('dictation-stats.'))
    assert.equal(pair.length, 2)
    assert.ok(pair.every(Boolean))
  }
})

test('daily is clipped to today and always has a today row', () => {
  const future = { ...dto, daily: [...dto.daily, { date: '2026-12-11', learned: 9, reviewed: 9, answers: 1, correct: 1, minutes: 9 }] }
  assert.equal(view.buildMinutesSeries(future, TODAY).length, 2)
  const noToday = { ...dto, daily: [dto.daily[0]] }
  const bars = view.buildLearningSeries(noToday, TODAY)
  assert.equal(bars[1].date, TODAY)
  assert.equal(bars[1].due, 5)
  assert.equal(view.buildMinutesSeries(noToday, TODAY)[1].minutes, 0)
})

test('localDateKey uses local calendar fields', () => {
  assert.equal(view.localDateKey(new Date(2026, 0, 5, 23, 59)), '2026-01-05')
  assert.equal(view.localDateKey(new Date(2026, 11, 31, 0, 0)), '2026-12-31')
})
