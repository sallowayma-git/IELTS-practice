import { t, formatUiDate, formatUiNumber, uiLocale } from '../../i18n/index.js'
import { practiceDay, practiceTime } from '../../utils/practice-day.js'
import { daysBetween } from '../checklist/checklistCore.js'
/**
 * History records — ONE shape for every activity.
 *
 *   {
 *     id, activity, kind, title, subtitle,
 *     occurredAt,                      // ISO string, '' when unknown
 *     durationSec,                     // whole seconds, 0 when unknown
 *     score: { value, scale, label, display },
 *     detailRoute,                     // vue-router location, or null
 *     savedDetail,                     // show archived answers when no paper route exists
 *     meta,                            // [[label, value], …] for exports
 *     raw                              // the normalized view model, untouched
 *   }
 *
 * Input is the camelCase view model from `api/history-view-model.js`.
 * Activity-specific knowledge lives in exactly two tables below
 * (`ACTIVITIES`, `adapters`); consumers never branch on the activity name.
 * A new activity (listening) is one entry in each table — or, until its
 * adapter exists, the generic fallback keeps its rows readable and the
 * activity tab appears on its own as soon as records exist.
 */

const BAND_AXIS = { min: 0, max: 9, gridLines: [0, 1.5, 3, 4.5, 6, 7.5, 9], decimals: 1 }
const percent = mean => formatUiNumber(mean, { style: 'percent', maximumFractionDigits: 0 })
const PERCENT_AXIS = { min: 0, max: 100, gridLines: [0, 20, 40, 60, 80, 100], decimals: 0 }

/**
 * Per-activity presentation data.
 *   scoreLabel — UI wording for the score (falls back to the backend label).
 *   score  — how the score filter behaves (null: no meaningful filter).
 *   analytics — has a rubric comparison table beyond the trend.
 *   kinds  — optional secondary filter (writing task type).
 *   trend  — how records are plotted (null: not plotted).
 *   summary — how the one-sentence summary counts and averages the activity.
 *   empty / start — the empty-state wording and where practice begins.
 */
export const ACTIVITIES = {
  reading: {
    get label() { return t('reading.reading') },
    get scoreLabel() { return t('reading.accuracy') },
    score: {
      scale: 'ratio',
      get label() { return t('history.reading-accuracy-range') },
      get unit() { return t('history.accuracy') },
      min: 0,
      max: 100,
      step: 1,
      divisor: 100,
      get error() { return t('history.reading-accuracy-must-be-between-0') }
    },
    kinds: [],
    summary: { get unit() { return t('history.attempts') }, get metric() { return t('reading.average-accuracy') }, format: percent },
    get empty() { return t('history.no-reading-records-yet-complete-a') },
    start: { get label() { return t('history.practice-reading') }, to: '/' },
    trend: {
      key: 'reading',
      get title() { return t('history.reading-accuracy') },
      ...PERCENT_AXIS,
      prefix: '',
      suffix: '%',
      plot: (value) => value * 100
    }
  },
  writing: {
    get label() { return t('reading.writing') },
    scoreLabel: 'Band',
    score: {
      scale: 'band9',
      get label() { return t('history.writing-band-score-range') },
      get unit() { return t('history.band-score') },
      min: 0,
      max: 9,
      step: 0.5,
      divisor: 1,
      get error() { return t('history.the-writing-band-score-must-be') }
    },
    kinds: [
      { value: 'task1', label: 'Task 1' },
      { value: 'task2', label: 'Task 2' }
    ],
    // The four-criteria comparison table only exists for writing.
    analytics: true,
    summary: { get unit() { return t('history.attempts') }, get metric() { return t('history.average-band-score') }, format: (mean) => mean.toFixed(1) },
    get empty() { return t('history.no-writing-records-yet-submit-an') },
    start: { get label() { return t('history.write-an-essay') }, to: '/writing' },
    trend: {
      key: 'writing',
      get title() { return t('history.writing-band-score') },
      ...BAND_AXIS,
      prefix: 'Band ',
      suffix: '',
      plot: (value) => value
    }
  },
  // Listening scores exactly like reading (0..1 ratio -> percentage), so it
  // shares the score filter and the summary metric wording.
  listening: {
    get label() { return t('history.listening') },
    get scoreLabel() { return t('reading.accuracy') },
    score: {
      scale: 'ratio',
      get label() { return t('history.listening-accuracy-range') },
      get unit() { return t('history.accuracy') },
      min: 0,
      max: 100,
      step: 1,
      divisor: 100,
      get error() { return t('history.listening-accuracy-must-be-between-0') }
    },
    kinds: [],
    summary: { get unit() { return t('listening.sets') }, get metric() { return t('reading.average-accuracy') }, format: percent },
    get empty() { return t('history.no-listening-records-yet-complete-a') },
    start: { get label() { return t('history.practice-listening') }, to: '/listening' },
    trend: {
      key: 'listening',
      get title() { return t('history.listening-accuracy') },
      ...PERCENT_AXIS,
      prefix: '',
      suffix: '%',
      plot: (value) => value * 100
    }
  }
}

export function isKnownActivity(value) {
  return Object.prototype.hasOwnProperty.call(ACTIVITIES, value)
}

export function activityLabel(activity) {
  return ACTIVITIES[activity]?.label || String(activity || '')
}

const isSuiteRow = item => Boolean(item.suiteId) && item.id === item.suiteId

// Both subjects share the suite overview and the merged review pages.
const suiteRoute = item => ({ name: item.status === 'completed' ? 'PracticeReadingSuiteReview' : 'PracticeReadingSuite', params: { sessionId: item.suiteId } })

export function readingReviewRoute(item) {
  if (isSuiteRow(item)) return suiteRoute(item)
  if (!item.assetId || !item.sessionId) return null
  const route = {
    name: 'PracticeReadingReview',
    params: { assetId: item.assetId, sessionId: item.sessionId }
  }
  if (item.suiteId) route.query = { suiteSessionId: item.suiteId }
  return route
}

export function listeningReviewRoute(item) {
  if (isSuiteRow(item)) return suiteRoute(item)
  if (!item.assetId || !item.sessionId) return null
  const route = {
    name: 'PracticeListeningReview',
    params: { assetId: item.assetId, attemptId: item.sessionId }
  }
  if (item.suiteId) route.query = { suiteSessionId: item.suiteId }
  return route
}

const WRITING_KINDS = {
  task1: 'Task 1',
  task2: 'Task 2'
}

/** activity -> fields that differ per activity. Everything else is shared. */
const adapters = {
  reading: (item) => ({
    kind: 'reading',
    subtitle: item.suiteId ? t('history.reading-set', { p0: (item.status === 'active' ? t('history.running-set', { done: item.suiteProgress ?? 0 }) : item.status !== 'completed' ? t('history.incomplete-set') : '') }) : t('reading.reading'),
    detailRoute: readingReviewRoute(item),
    meta: [['Session', item.sessionId || ''], ['Asset', item.assetId || '']]
  }),
  writing: (item) => ({
    kind: item.taskType || 'unlabeled',
    subtitle: WRITING_KINDS[item.taskType] || t('history.unlabelled'),
    detailRoute: { name: 'Result', params: { sessionId: item.id } },
    meta: []
  }),
  listening: (item) => ({
    kind: 'listening',
    subtitle: item.suiteId ? t('history.listening-set', { p0: (item.status === 'active' ? t('history.listening-running-set', { done: item.suiteProgress ?? 0 }) : item.status !== 'completed' ? t('history.incomplete-set') : '') }) : t('history.listening'),
    detailRoute: listeningReviewRoute(item),
    meta: [['Session', item.sessionId || ''], ['Asset', item.assetId || '']]
  })
}

const fallbackAdapter = (item) => ({
  kind: item.activity,
  subtitle: activityLabel(item.activity),
  detailRoute: null,
  meta: []
})

export function toRecord(item) {
  const adapted = (adapters[item.activity] || fallbackAdapter)(item)
  const estimate = item.activity === 'writing' && item.scoreEstimate === true
  return {
    id: item.id,
    status: item.status,
    activity: item.activity,
    title: item.title,
    occurredAt: item.submittedAt || '',
    durationSec: Number(item.duration) || 0,
    score: {
      // The card and export keep the displayed estimate. Numeric consumers
      // such as trend, comparison, summary and review use scored samples only.
      value: estimate ? null : item.scoreValue,
      scale: item.scoreScale,
      label: estimate ? t('history.offline-estimate') : ACTIVITIES[item.activity]?.scoreLabel || item.scoreLabel,
      display: item.scoreDisplay
    },
    ...adapted,
    savedDetail: !adapted.detailRoute && /^(zyz-reading|atlas-listening):/.test(item.id),
    raw: item
  }
}

export function formatDuration(seconds) {
  const total = Math.max(0, Math.round(Number(seconds) || 0))
  if (total === 0) return '—'
  const minutes = Math.floor(total / 60)
  const rest = total % 60
  return minutes > 0 ? `${minutes}m ${rest}s` : `${rest}s`
}

export function formatOccurredAt(value) {
  return [practiceDay(value), formatClock(value)].filter(Boolean).join(' ')
}

const pad2 = (value) => String(value).padStart(2, '0')
const weekdays = () => [t('history.sunday'), t('history.monday'), t('history.tuesday'), t('history.wednesday'), t('history.thursday'), t('history.friday'), t('history.saturday')]

/** Local wall-clock time of a record, "09:30" ('' when unknown). */
export function formatClock(value) {
  const time = practiceTime(value)
  if (!time || time.day === value) return ''
  return `${pad2(Math.floor(time.minute / 60))}:${pad2(time.minute % 60)}`
}

/** "今天 · 10月5日 星期一", "昨天 · …", "10月3日 星期五", "2025年12月3日 星期三". */
export function formatDayHeading(value, now = new Date()) {
  const day = practiceDay(value)
  if (!day) return t('history.unknown-time')
  const today = practiceDay(now)
  const date = new Date(`${day}T00:00:00Z`)
  const month = t('history.label-2', { p0: date.getUTCMonth() + 1, p1: date.getUTCDate() })
  const year = day.slice(0, 4) === today.slice(0, 4) ? '' : t('history.label-3', { p0: date.getUTCFullYear() })
  const plain = uiLocale.value === 'zh-CN'
    ? `${year}${month} ${weekdays()[date.getUTCDay()]}`
    : formatUiDate(date, { month: 'long', day: 'numeric', weekday: 'long', year: year ? 'numeric' : undefined, timeZone: 'UTC' })
  const age = daysBetween(day, today)
  if (age === 0) return t('history.today', { p0: (plain) })
  if (age === 1) return t('history.yesterday', { p0: (plain) })
  return plain
}

/**
 * Newest first by `occurredAt`, whatever order the records arrive in.
 * Stable (equal times keep their given order); unknown times go last.
 * `list_history` already pages one globally newest-first query across every
 * activity, so this never moves a record across a page boundary — it only
 * guarantees the order the day groups below rely on.
 */
export function sortNewestFirst(records) {
  const time = (record) => {
    const value = Date.parse(record.occurredAt || '')
    return Number.isNaN(value) ? -Infinity : value
  }
  return [...records].sort((left, right) => time(right) - time(left))
}

/**
 * Records grouped by local calendar day, newest day first. Records without a
 * usable time share one trailing group.
 */
export function groupByDay(records, now = new Date()) {
  const groups = new Map()
  for (const record of sortNewestFirst(records)) {
    const key = practiceDay(record.occurredAt) || 'unknown'
    if (!groups.has(key)) {
      groups.set(key, { key, label: formatDayHeading(key, now), records: [] })
    }
    groups.get(key).records.push(record)
  }
  return [...groups.values()]
}

/** The part of `subtitle` that says more than the activity name ("套题", "Task 2"). */
export function recordDetail(record) {
  const label = activityLabel(record.activity)
  if (!record.subtitle.startsWith(label)) return record.subtitle
  return record.subtitle.slice(label.length).replace(/^\s*·\s*/, '')
}

/** "09:30 · 用时 12m 0s" — empty parts are dropped. */
export function recordTimeLine(record) {
  const duration = record.durationSec > 0 ? t('history.time-spent-2', { p0: (formatDuration(record.durationSec)) }) : ''
  return [formatClock(record.occurredAt), duration].filter(Boolean).join(' · ')
}

/** Per activity: how many records, and the sum/count of their numeric scores. */
function totalsByActivity(records) {
  const totals = {}
  for (const record of records) {
    if (!ACTIVITIES[record.activity]?.summary) continue
    if (record.status && record.status !== 'completed') continue
    const entry = totals[record.activity] ??= { count: 0, sum: 0, scored: 0, suites: 0, marks: 0, correct: 0, covered: 0 }
    if (record.raw?.suiteId && record.id === record.raw.suiteId) entry.suites++
    entry.count += 1
    const value = record.score.value
    if (value === null || value === undefined || !Number.isFinite(Number(value))) continue
    if (record.raw?.questionCount && record.raw.correctCount != null) { entry.marks += record.raw.questionCount; entry.correct += Number(record.raw.correctCount) || 0; entry.covered++ }
    entry.sum += Number(value)
    entry.scored += 1
  }
  return totals
}

/**
 * Per-activity summary parts, in ACTIVITIES order: `label` ("阅读 12 篇") and
 * `detail` ("平均正确率 76%", '' when nothing is scored).
 */
export function summaryStats(records, totals = totalsByActivity(records)) {
  return Object.keys(ACTIVITIES)
    .filter((activity) => totals[activity])
    .map((activity) => {
      const { unit, metric, format } = ACTIVITIES[activity].summary
      const entry = totals[activity]
      const average = metric && entry.scored > 0 ? format(activity === 'reading' && entry.marks > 0 && entry.covered === entry.scored ? entry.correct / entry.marks : entry.sum / entry.scored) : ''
      return {
        activity,
        label: activity === 'reading' && entry.suites ? t('history.reading-sets-individual-passages', { p0: (entry.suites), p1: (entry.count-entry.suites) }) : t('history.summary-count', { subject: activityLabel(activity), count: entry.count, unit }),
        detail: average ? `${metric} ${average}` : ''
      }
    })
}

/**
 * One deterministic sentence about a set of records, e.g.
 * "全部记录：阅读 12 篇，平均正确率 76%；写作 3 篇，平均 Band 6.5。"
 * Clause wording comes from each activity's `summary`; '' when nothing counts.
 */
export function summarizeRecords(records, scopeLabel = t('history.all-records'), totals) {
  const clauses = summaryStats(records, totals).map((stat) => (stat.detail ? t('history.summary-count-and-mean', { count: stat.label, score: stat.detail }) : stat.label))
  return clauses.length > 0 ? t('history.summary-sentence', { scope: scopeLabel, clauses: clauses.join(t('history.summary-separator')) }) : ''
}

// Score tone floors: a score at or above `success` is good, at or above `warning` is fair.
const TONE_FLOORS = {
  reading: { success: 0.75, warning: 0.5 }, // ratio, 0–1
  listening: { success: 0.75, warning: 0.5 }, // ratio, 0–1
  writing: { success: 6.5, warning: 5.5 } // Band
}

/** 'success' | 'warning' | 'danger' for a scored record, '' when unscored. */
export function scoreTone(record) {
  const raw = record.score.value
  if (raw === null || raw === undefined || raw === '') return ''
  const value = Number(raw)
  const floor = TONE_FLOORS[record.activity]
  if (!Number.isFinite(value) || !floor) return ''
  if (value >= floor.success) return 'success'
  return value >= floor.warning ? 'warning' : 'danger'
}

/**
 * Trend series for the chart block: records are grouped by the activity's
 * own `trend` config, oldest first, the last `limit` points of each series.
 * Activities without a trend config, and records without a score, are not
 * plotted.
 */
export function buildTrendSeries(records, limit = 15) {
  const ordered = [...records].sort(
    (left, right) => Date.parse(left.occurredAt || '') - Date.parse(right.occurredAt || '')
  )
  const groups = new Map()
  for (const record of ordered) {
    const trend = ACTIVITIES[record.activity]?.trend
    if ((record.status && record.status !== 'completed') || !trend || record.score.value === null || record.score.value === undefined) continue
    if (!groups.has(trend.key)) groups.set(trend.key, { trend, points: [] })
    const [, month, day] = practiceDay(record.occurredAt).split('-').map(Number)
    groups.get(trend.key).points.push({
      date: day ? `${month}/${day}` : '—',
      ...(record.activity === 'reading' ? { practiceLabel: (record.isSuite ?? (record.raw?.suiteId && record.id === record.raw.suiteId)) ? t('listening.full-set') : t('history.single-passage') } : {}),
      score: trend.plot(Number(record.score.value))
    })
  }
  const order = Object.values(ACTIVITIES).map((config) => config.trend?.key)
  const byTable = [...groups.values()].sort((a, b) => order.indexOf(a.trend.key) - order.indexOf(b.trend.key))
  return byTable.map(({ trend, points }) => ({
    key: trend.key,
    title: trend.title,
    total: points.length,
    data: points.slice(-limit),
    minScore: trend.min,
    maxScore: trend.max,
    gridLines: trend.gridLines,
    scorePrefix: trend.prefix,
    scoreSuffix: trend.suffix,
    axisLabelDecimals: trend.decimals
  }))
}

/**
 * Score-filter validation against the active activity's score config.
 * Returns an error message, or '' when valid.
 */
export function validateScoreRange(config, min, max) {
  const hasValue = (value) => value !== null && value !== undefined && value !== ''
  const hasRange = hasValue(min) || hasValue(max)
  if (!hasRange) return ''
  if (!config) return t('history.select-reading-or-writing-before-filtering')
  if (hasValue(min) && hasValue(max) && Number(min) > Number(max)) return t('history.the-minimum-score-cannot-exceed-the')
  for (const value of [min, max]) {
    if (!hasValue(value)) continue
    const numeric = Number(value)
    if (!Number.isFinite(numeric) || numeric < config.min || numeric > config.max) return config.error
  }
  return ''
}

/** Filter-form score value -> list_history query value (reading: % -> ratio). */
export function scoreToQuery(config, value) {
  if (!config || value === null || value === undefined || value === '') return null
  return Number(value) / config.divisor
}
