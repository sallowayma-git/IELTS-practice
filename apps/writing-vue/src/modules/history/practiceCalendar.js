import { localDayOf } from '../checklist/checklistCore.js'
import { practiceDay } from '../../utils/practice-day.js'

// The selected month is a displayed calendar page. Its query keys name days
// directly, with no UTC conversion of the page's first or last midnight.
export function practiceMonth(date) {
  const start = new Date(date.getFullYear(), date.getMonth(), 1)
  const end = new Date(date.getFullYear(), date.getMonth() + 1, 1)
  return {
    start,
    end,
    startDate: localDayOf(start),
    endDate: localDayOf(end.getTime() - 1)
  }
}

export function dailyPracticeCounts(items, { start, end }) {
  const counts = new Map()
  const first = localDayOf(start)
  const next = localDayOf(end)
  for (const item of items) {
    if (item.status !== 'completed' || !item.submittedAt) continue
    const date = practiceDay(item.submittedAt)
    if (date < first || date >= next) continue
    const day = Number(date.slice(8))
    counts.set(day, (counts.get(day) || 0) + 1)
  }
  return counts
}

/** Inclusive local-day bounds of a `practiceMonth` for `history_activity_days`. */
export function practiceDayRange({ start, end }) {
  return { startDay: localDayOf(start), endDay: localDayOf(end.getTime() - 1) }
}

/** `history_activity_days` rows ({ day: 'YYYY-MM-DD', count }) as a day-of-month → count map. */
export function activityDayCounts(rows) {
  const counts = new Map()
  for (const { day, count } of rows) {
    const date = Number(String(day).slice(8, 10))
    counts.set(date, (counts.get(date) || 0) + count)
  }
  return counts
}
