/**
 * Overview dashboard: pure functions over history records (`toRecord` output).
 * No Vue, no I/O. Reading score.value is a 0–1 ratio; writing score.value is a band.
 */
import { ACTIVITIES, buildTrendSeries, sortNewestFirst } from '../history/records.js'
import { t, formatUiDate, uiLocale } from '../../i18n/index.js'
import { practiceDay } from '../../utils/practice-day.js'

const DAY_MS = 86_400_000
const AVERAGE_WINDOW = 10
const RECENT_LIMIT = 6

/** Local calendar day as an integer, so day arithmetic ignores clock time and DST. */
export function dayIndex(value) {
  const day = practiceDay(value)
  return day ? dayKeyIndex(day) : null
}

/** Local calendar day `YYYY-MM-DD` (as `history_activity_days` returns it) as the same integer. */
const dayKeyIndex = (day) => {
  const [year, month, date] = String(day).split('-').map(Number)
  return Math.round(Date.UTC(year, month - 1, date) / DAY_MS)
}

function lastSevenDays(days, now) {
  const today = dayIndex(now)
  const counts = new Map()
  for (const row of days) {
    const day = dayKeyIndex(row.day)
    if (!(day > today - 7 && day <= today && row.count > 0)) continue
    counts.set(row.activity, (counts.get(row.activity) || 0) + row.count)
  }
  const total = [...counts.values()].reduce((sum, count) => sum + count, 0)
  return { counts, total }
}

/** Practices on today or one of the six days before, optionally by activity. */
export function weekCount(days, now = new Date(), activity = '') {
  const { counts, total } = lastSevenDays(days, now)
  return activity ? counts.get(activity) || 0 : total
}

function weekSummary(days, now) {
  const { counts, total } = lastSevenDays(days, now)
  const breakdown = [...counts].map(([activity, count]) => {
    const label = activity === 'vocabulary' ? t('checklist.list-vocabulary')
      : ACTIVITIES[activity]?.label || t('dashboard.other')
    return { activity, label, count }
  })
  return {
    total, breakdown,
    reading: counts.get('reading') || 0,
    writing: counts.get('writing') || 0,
    listening: counts.get('listening') || 0
  }
}

const scoredOf = (records, activity) => sortNewestFirst(records)
  .filter((record) => record.activity === activity && Number.isFinite(record.score?.value))

const mean = (records) => {
  const marks=records.reduce((sum,r)=>sum+(Number(r.raw?.questionCount)||0),0)
  if (records[0]?.activity==='reading' && marks>0 && records.every(r=>r.raw?.questionCount)) return records.reduce((sum,r)=>sum+(Number(r.raw.correctCount)||0),0)/marks
  return records.reduce((sum, record) => sum + record.score.value, 0) / records.length
}

/**
 * Mean score of the last `n` scored attempts of one activity, and its change
 * against the `n` attempts before them. value/delta are null when there is
 * nothing to average / nothing to compare with. Delta is in score units.
 */
export function recentAverage(records, activity, n = AVERAGE_WINDOW) {
  const scored = scoredOf(records, activity)
  if (scored.length === 0) return { value: null, delta: null, count: 0 }
  const latest = scored.slice(0, n)
  const previous = scored.slice(n, 2 * n)
  const value = mean(latest)
  return {
    value,
    delta: previous.length > 0 ? value - mean(previous) : null,
    count: latest.length
  }
}

/** Consecutive local days with at least one practice, ending today or yesterday. */
export function streakDays(days, now = new Date()) {
  const practiced = new Set(days.filter(row => row.count > 0).map((row) => dayKeyIndex(row.day)))
  const today = dayIndex(now)
  let cursor = practiced.has(today) ? today : today - 1
  let streak = 0
  while (practiced.has(cursor)) {
    streak += 1
    cursor -= 1
  }
  return streak
}

/** The `n` newest records, newest first, whatever activity they belong to. */
export function recentRecords(records, n = RECENT_LIMIT) {
  return sortNewestFirst(records).slice(0, n)
}

/** Calendar days take precedence over elapsed hours across midnight and DST. */
export function relativeTime(value, now = new Date()) {
  const day = practiceDay(value)
  if (!day) return ''
  const days = dayIndex(now) - dayKeyIndex(day)
  if (days === 1) return t('dashboard.yesterday')
  if (days < 0 || days >= 7 || value === day) return shortDate(day)
  const relative = new Intl.RelativeTimeFormat(uiLocale.value)
  if (days > 1) return relative.format(-days, 'day')
  const minutes = Math.floor((now.getTime() - new Date(value).getTime()) / 60_000)
  if (minutes < 1) return t('dashboard.now')
  return minutes < 60 ? relative.format(-minutes, 'minute') : relative.format(-Math.floor(minutes / 60), 'hour')
}

const shortDate = day => formatUiDate(day, { month: 'short', day: 'numeric', timeZone: 'UTC' })

export function formatTodayLabel(now = new Date()) {
  const day = practiceDay(now)
  return day ? `${shortDate(day)} · ${formatUiDate(day, { weekday: 'short', timeZone: 'UTC' })}` : ''
}

/** Average for display: reading as a whole percent, writing as one decimal Band. */
export function formatAverage(activity, value) {
  if (value === null || value === undefined) return '—'
  return activity === 'reading' ? `${Math.round(value * 100)}%` : value.toFixed(1)
}

/** Change against the previous window, with a tone for the colour class. */
export function formatDelta(activity, delta) {
  if (delta === null || delta === undefined) return { text: '', tone: '' }
  if (activity === 'reading') {
    const points = Math.round(delta * 100)
    if (points === 0) return { text: t('history.no-change'), tone: 'flat' }
    return { text: `${points > 0 ? '+' : ''}${points}%`, tone: points > 0 ? 'up' : 'down' }
  }
  const band = Math.round(delta * 10) / 10
  if (band === 0) return { text: t('history.no-change'), tone: 'flat' }
  return { text: `${band > 0 ? '+' : ''}${band.toFixed(1)}`, tone: band > 0 ? 'up' : 'down' }
}

/** Trend series key that a record belongs to ('' when it is not plotted). */
const trendKeyOf = (record) => ACTIVITIES[record.activity]?.trend?.key || ''

/** The series of the most recently attempted activity, else the first series. */
export function defaultTrendKey(trendSeries, records) {
  const keys = new Set(trendSeries.map((series) => series.key))
  const newest = sortNewestFirst(records).find((record) => keys.has(trendKeyOf(record)))
  return newest ? trendKeyOf(newest) : (trendSeries[0]?.key || '')
}

/**
 * Everything the overview renders. `records` is the recent slice of history
 * (scores, trends, recent list); `days` is the whole-history activity-day
 * aggregate (streak and last seven days).
 */
export function buildDashboard(records, days, now = new Date()) {
  const recent = recentRecords(records).map((record) => ({ record, ago: relativeTime(record.occurredAt, now) }))
  const trendSeries = buildTrendSeries(records)
  return {
    week: weekSummary(days, now),
    reading: recentAverage(records, 'reading'),
    writing: recentAverage(records, 'writing'),
    streak: streakDays(days, now),
    lastLabel: recent[0]?.ago || '',
    recent,
    trendSeries,
    defaultTrendKey: defaultTrendKey(trendSeries, records)
  }
}
