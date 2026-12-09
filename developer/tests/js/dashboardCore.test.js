#!/usr/bin/env node
/** Pure overview-dashboard functions: run with `node developer/tests/js/dashboardCore.test.js`. */
import assert from 'node:assert/strict'
import {
  buildDashboard,
  dayIndex,
  defaultTrendKey,
  formatDelta,
  recentAverage,
  recentRecords,
  streakDays,
  weekCount
} from '../../../apps/writing-vue/src/modules/dashboard/dashboardCore.js'

// Local-time ISO helpers so the tests do not depend on the machine's zone.
const at = (y, m, d, hh = 9) => new Date(y, m - 1, d, hh, 0, 0).toISOString()
const NOW = new Date(2026, 9, 19, 12, 0, 0) // 2026-10-19 local noon
const reading = (occurredAt, value) => ({ activity: 'reading', occurredAt, score: { value } })
const writing = (occurredAt, value) => ({ activity: 'writing', occurredAt, score: { value } })

const day = (y, m, d, activity = 'reading', count = 1) =>
  ({ day: `${y}-${String(m).padStart(2, '0')}-${String(d).padStart(2, '0')}`, activity, count })

function testWeekCountWindowIsSevenLocalDays() {
  const days = [
    day(2026, 10, 19), // today
    day(2026, 10, 13, 'writing', 2), // 6 days ago: inside
    day(2026, 10, 12), // 7 days ago: outside
    day(2026, 10, 20) // future: outside
  ]
  assert.equal(weekCount(days, NOW), 3)
  assert.equal(weekCount(days, NOW, 'writing'), 2)
  assert.equal(weekCount([], NOW), 0)
}

function testRecentAverageUsesLastNAndComparesWithPrevious() {
  const scores = [0.9, 0.8, 0.7, 0.6, 0.5, 0.4, 0.3, 0.2, 0.1, 0.0, 0.5, 0.5]
  const records = scores.map((value, index) => reading(at(2026, 10, 19 - index), value))
  const result = recentAverage(records, 'reading', 10)
  assert.equal(result.count, 10)
  assert.ok(Math.abs(result.value - 0.45) < 1e-9, `mean of newest 10 was ${result.value}`)
  assert.ok(Math.abs(result.delta - (0.45 - 0.5)) < 1e-9, `delta was ${result.delta}`)
}

function testRecentAverageHandlesEmptyAndUnpairedActivities() {
  assert.deepEqual(recentAverage([], 'writing'), { value: null, delta: null, count: 0 })
  const onlyOne = recentAverage([writing(at(2026, 10, 18), 6.5), reading(at(2026, 10, 18), 0.4)], 'writing')
  assert.equal(onlyOne.value, 6.5)
  assert.equal(onlyOne.delta, null, 'no previous window means no delta')
  const unscored = recentAverage([writing(at(2026, 10, 18), null)], 'writing')
  assert.equal(unscored.value, null, 'records without a score do not count')
}

function testStreakEndsTodayOrYesterday() {
  assert.equal(streakDays([day(2026, 10, 19), day(2026, 10, 18), day(2026, 10, 17)], NOW), 3)
  assert.equal(streakDays([day(2026, 10, 18), day(2026, 10, 17)], NOW), 2)
  assert.equal(streakDays([day(2026, 10, 19), day(2026, 10, 17)], NOW), 1)
  assert.equal(streakDays([day(2026, 10, 15)], NOW), 0)
  assert.equal(streakDays([], NOW), 0)
  assert.equal(dayIndex(at(2026, 10, 19, 23)) - dayIndex(at(2026, 10, 19, 1)), 0, 'same local day')
}

function testRecentRecordsNewestFirstAndLimited() {
  const records = [
    reading(at(2026, 10, 1), 0.1),
    writing(at(2026, 10, 3), 6),
    reading(at(2026, 10, 2), 0.2)
  ]
  const top = recentRecords(records, 2)
  assert.deepEqual(top.map((record) => record.occurredAt), [at(2026, 10, 3), at(2026, 10, 2)])
  assert.equal(records.length, 3, 'input is not mutated')
}

function testDashboardStreakComesFromTheDayAggregate() {
  // 130 consecutive days of aggregate rows, but only a short recent record slice.
  const days = Array.from({ length: 130 }, (_, index) => {
    const date = new Date(2026, 9, 19 - index)
    return day(date.getFullYear(), date.getMonth() + 1, date.getDate())
  })
  const records = Array.from({ length: 12 }, (_, index) => reading(at(2026, 10, 19 - index), 0.5))
  const dashboard = buildDashboard(records, days, NOW)
  assert.equal(dashboard.streak, 130, 'streak reads every day, not just the recent slice')
  assert.equal(dashboard.week.total, 7, 'this week counts the last seven local days')
  assert.equal(dashboard.week.reading, 7)
  assert.equal(dashboard.reading.count, 10, 'the average still uses only the newest ten')
  assert.equal(dashboard.recent.length, 6, 'the recent list stays short')
  assert.equal(records.length, 12, 'input is not mutated')
}

function testDeltaFormatting() {
  assert.deepEqual(formatDelta('reading', 0.03), { text: '+3%', tone: 'up' })
  assert.deepEqual(formatDelta('reading', -0.02), { text: '-2%', tone: 'down' })
  assert.deepEqual(formatDelta('reading', 0.001), { text: '持平', tone: 'flat' })
  assert.deepEqual(formatDelta('writing', 0.5), { text: '+0.5', tone: 'up' })
  assert.deepEqual(formatDelta('writing', null), { text: '', tone: '' })
}

function testDefaultTrendKeyFollowsNewestAttempt() {
  const records = [reading(at(2026, 10, 1), 0.5), writing(at(2026, 10, 5), 6)]
  const series = [{ key: 'reading' }, { key: 'writing' }]
  assert.equal(defaultTrendKey(series, records), 'writing')
  assert.equal(defaultTrendKey([{ key: 'reading' }], records), 'reading')
  assert.equal(defaultTrendKey([], records), '')
}

const tests = [
  testWeekCountWindowIsSevenLocalDays,
  testRecentAverageUsesLastNAndComparesWithPrevious,
  testRecentAverageHandlesEmptyAndUnpairedActivities,
  testStreakEndsTodayOrYesterday,
  testRecentRecordsNewestFirstAndLimited,
  testDashboardStreakComesFromTheDayAggregate,
  testDeltaFormatting,
  testDefaultTrendKeyFollowsNewestAttempt
]
for (const test of tests) test()
console.log(`dashboardCore: ${tests.length} tests passed`)
