#!/usr/bin/env node
/** Pure overview-dashboard functions: run with `node developer/tests/js/dashboardCore.test.js`. */
import assert from 'node:assert/strict'
import { applyUiLocale } from '../../../apps/writing-vue/src/i18n/index.js'
import {
  buildDashboard,
  dayIndex,
  defaultTrendKey,
  formatDelta,
  formatTodayLabel,
  recentAverage,
  recentRecords,
  relativeTime,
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

function testMondayIncludesSundayListeningAndAllCountedActivities() {
  const sunday = day(2026, 10, 18, 'listening')
  const days = [day(2026, 10, 12), sunday, day(2026, 10, 20)]
  const result = buildDashboard([], days, NOW)
  assert.equal(result.week.total, 1)
  assert.equal(result.week.listening, 1)
  assert.deepEqual(result.week.breakdown, [{ activity: 'listening', label: '听力', count: 1 }])
  const more = buildDashboard([], [...days, day(2026, 10, 13, 'vocabulary', 2), sunday], NOW)
  assert.equal(more.week.total, 4)
  assert.equal(more.week.breakdown.reduce((sum, row) => sum + row.count, 0), more.week.total)
  assert.deepEqual(more.week.breakdown.map(row => row.label), ['听力', '词汇'])
}

function testOverviewChangesLanguageAndDateWithoutChangingTheActivity() {
  globalThis.window = { __LAN_MODE__: true, __LAN_TIME_ZONE__: 'Asia/Shanghai' }
  const sunday = new Date('2026-10-18T15:59:00Z')
  const monday = new Date('2026-10-18T16:00:00Z')
  try {
    assert.match(formatTodayLabel(sunday), /10月18日/)
    assert.equal(relativeTime(sunday, monday), '昨天')
    applyUiLocale('en-US')
    assert.equal(formatTodayLabel(monday), 'Oct 19 · Mon')
    assert.equal(relativeTime(sunday, monday), 'Yesterday')
    assert.equal(relativeTime(monday, monday), 'Just now')
    assert.equal(relativeTime(monday, new Date(monday.getTime() + 60_000)), '1 minute ago')
    assert.equal(relativeTime(monday, new Date(monday.getTime() + 7_200_000)), '2 hours ago')
    assert.equal(formatDelta('reading', 0).text, 'No change')
    const model = buildDashboard([], [day(2026, 10, 18, 'listening')], monday)
    assert.deepEqual(model.week.breakdown, [{ activity: 'listening', label: 'Listening', count: 1 }])
    window.__LAN_TIME_ZONE__ = 'America/New_York'
    assert.equal(relativeTime('2026-03-08T04:30:00Z', new Date('2026-03-09T04:30:00Z')), '2 days ago')
    assert.equal(relativeTime('2026-11-01T04:30:00Z', new Date('2026-11-02T04:30:00Z')), '24 hours ago')
  } finally {
    applyUiLocale('zh-CN')
    delete globalThis.window
  }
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
  assert.equal(dashboard.week.total, 7, 'counts the last seven local days')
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
  testMondayIncludesSundayListeningAndAllCountedActivities,
  testOverviewChangesLanguageAndDateWithoutChangingTheActivity,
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
