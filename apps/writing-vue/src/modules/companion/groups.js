/** Sidebar grouping: pinned first, then by recency of the last message. */

const DAY = 86_400_000

const startOfDay = (date) => new Date(date.getFullYear(), date.getMonth(), date.getDate()).getTime()

export function recencyKey(iso, now = new Date()) {
  const time = new Date(iso).getTime()
  if (!Number.isFinite(time)) return 'older'
  const age = startOfDay(now) - startOfDay(new Date(time))
  if (age <= 0) return 'today'
  if (age <= DAY) return 'yesterday'
  return age <= 6 * DAY ? 'week' : 'older'
}

export const GROUP_ORDER = ['pinned', 'today', 'yesterday', 'week', 'older']

/** @returns {Array<{ key: string, items: object[] }>} only non-empty groups, in display order. */
export function groupThreads(items, now = new Date()) {
  const buckets = new Map(GROUP_ORDER.map((key) => [key, []]))
  for (const item of items) buckets.get(item.pinned ? 'pinned' : recencyKey(item.lastMessageAt, now)).push(item)
  return GROUP_ORDER.map((key) => ({ key, items: buckets.get(key) })).filter((group) => group.items.length)
}
