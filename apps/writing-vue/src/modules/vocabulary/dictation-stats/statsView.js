// Pure view-model for the dictation statistics panel (no Vue, no I/O).
export const RANGE_OPTIONS = [7, 14, 30]
export const DEFAULT_RANGE = 7
export const RANGE_PREF_KEY = 'vocabulary-dictation-stats-range'
export const MODE_ORDER = ['dictation', 'recall', 'listen_choice', 'word_choice']
const FUTURE_DAYS = 3
const DAY_MS = 86400000

export function normalizeRange(value) {
  const days = Number(value)
  return RANGE_OPTIONS.includes(days) ? days : DEFAULT_RANGE
}

export function localDateKey(date = new Date()) {
  const pad = n => String(n).padStart(2, '0')
  return `${date.getFullYear()}-${pad(date.getMonth() + 1)}-${pad(date.getDate())}`
}

// Whole days from `today` to `date` (negative = past). Both are YYYY-MM-DD.
export function dayOffset(date, today) {
  return Math.round((Date.parse(`${date}T00:00:00Z`) - Date.parse(`${today}T00:00:00Z`)) / DAY_MS)
}

const RELATIVE_KEYS = { '-2': 'before-yesterday', '-1': 'yesterday', 0: 'today', 1: 'tomorrow', 2: 'after-tomorrow' }

// Returns { key, params } for i18n; key is null when the label is a plain MM-DD.
export function relativeDayLabel(date, today) {
  const key = RELATIVE_KEYS[dayOffset(date, today)]
  if (key) return { key: `dictation-stats.day-${key}`, text: '' }
  const offset = dayOffset(date, today)
  if (offset > 0) return { key: 'dictation-stats.day-in', text: '', n: offset }
  return { key: null, text: String(date).slice(5) }
}

export function accuracyPercent(correct, answers) {
  return answers > 0 ? Math.round((correct / answers) * 100) : 0
}

const num = value => Number(value) || 0

function dueByDate(due, today) {
  const map = new Map()
  for (const row of due || []) {
    const date = dayOffset(row.date, today) < 0 ? today : row.date
    map.set(date, (map.get(date) || 0) + num(row.count))
  }
  return map
}

function futureDates(today, count) {
  const base = Date.parse(`${today}T00:00:00Z`)
  return Array.from({ length: count }, (_, i) => new Date(base + (i + 1) * DAY_MS).toISOString().slice(0, 10))
}

// Daily rows up to today, oldest first; always ends with a (possibly zero) today row.
export function normalizeDaily(stats, today) {
  const rows = (stats?.daily || []).filter(d => d.date <= today)
  if (rows.some(d => d.date === today)) return rows
  return [...rows, { date: today, learned: 0, reviewed: 0, answers: 0, correct: 0, minutes: 0 }]
}

// Window days (oldest first, ending today) followed by tomorrow..+3 days of due counts.
export function buildLearningSeries(stats, today) {
  const dueMap = dueByDate(stats?.due, today)
  const past = normalizeDaily(stats, today).map(d => ({
    date: d.date, learned: num(d.learned), reviewed: num(d.reviewed), due: d.date === today ? dueMap.get(today) || 0 : 0
  }))
  const future = futureDates(today, FUTURE_DAYS).map(date => ({ date, learned: 0, reviewed: 0, due: dueMap.get(date) || 0 }))
  return [...past, ...future].map(b => ({ ...b, total: b.learned + b.reviewed + b.due, future: b.date > today }))
}

export function buildMinutesSeries(stats, today) {
  return normalizeDaily(stats, today).map(d => ({ date: d.date, minutes: num(d.minutes), total: num(d.minutes) }))
}

export function buildModeRows(stats) {
  const byMode = new Map((stats?.byMode || []).map(m => [m.practiceMode, m]))
  return MODE_ORDER.map(mode => {
    const row = byMode.get(mode)
    const answers = num(row?.answers)
    return { mode, answers, correct: num(row?.correct), accuracy: accuracyPercent(num(row?.correct), answers) }
  })
}

export function todayDue(stats, today) {
  return dueByDate(stats?.due, today).get(today) || 0
}

export function isEmptyStats(stats) {
  if (!stats) return true
  const totals = stats.totals || {}
  const anyDaily = (stats.daily || []).some(d => num(d.answers) || num(d.learned) || num(d.reviewed))
  return !anyDaily && !num(totals.learned) && !num(totals.minutes) && !num(totals.openMistakes) && !num(totals.known)
}

export function buildKpis(stats) {
  const today = stats?.today || {}
  const totals = stats?.totals || {}
  return {
    todayWords: num(today.learned) + num(today.reviewed),
    todayMinutes: num(today.minutes),
    totalWords: num(totals.learned),
    totalMinutes: num(totals.minutes),
    todayAccuracy: accuracyPercent(num(today.correct), num(today.answers)),
    todayAnswers: num(today.answers),
    openMistakes: num(totals.openMistakes),
    known: num(totals.known)
  }
}

// Smallest integer "nice" step (1/2/2.5/5 x 10^k) giving at most `steps` ticks over [0, max].
export function niceScale(max, steps = 4) {
  const top = Math.max(1, Math.ceil(num(max)))
  const raw = top / steps
  const mag = 10 ** Math.floor(Math.log10(raw))
  const candidates = [1, 2, 2.5, 5, 10].map(m => m * mag).filter(Number.isInteger)
  const step = Math.max(1, candidates.find(s => s >= raw))
  const count = Math.ceil(top / step)
  return { step, max: step * count, ticks: Array.from({ length: count + 1 }, (_, i) => i * step) }
}
