// Calendar months are local. The history query filters UTC dates, so fetch
// the full UTC span and trim the two boundary days after parsing timestamps.
export function practiceMonth(date) {
  const start = new Date(date.getFullYear(), date.getMonth(), 1)
  const end = new Date(date.getFullYear(), date.getMonth() + 1, 1)
  return {
    start,
    end,
    startDate: start.toISOString().slice(0, 10),
    endDate: new Date(end.getTime() - 1).toISOString().slice(0, 10)
  }
}

export function dailyPracticeCounts(items, { start, end }) {
  const counts = new Map()
  for (const item of items) {
    if (item.status !== 'completed' || !item.submittedAt) continue
    const date = new Date(item.submittedAt)
    if (!(date >= start && date < end)) continue
    const day = date.getDate()
    counts.set(day, (counts.get(day) || 0) + 1)
  }
  return counts
}
