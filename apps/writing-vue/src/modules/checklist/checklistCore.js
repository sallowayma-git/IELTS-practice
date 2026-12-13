// Pure checklist rules: which tasks a view shows, in what groups and order.
// No Vue or Tauri imports so node:test can load it.

/** Built-in lists with a practice page behind them. */
export const PRACTICE_LISTS = Object.freeze(['reading', 'listening', 'writing', 'speaking', 'vocabulary'])
/** Lists whose submissions can complete a task. Speaking has none. */
export const AUTO_CHECK_LISTS = Object.freeze(['reading', 'listening', 'writing', 'vocabulary'])
export const LIST_COLORS = Object.freeze(['cobalt', 'vermilion', 'grass', 'mustard', 'pink', 'sky', 'olive', 'stone'])
/** Highest first, as the flags are drawn. */
export const PRIORITIES = Object.freeze([3, 2, 1, 0])
/** Repeat rules are weekday numbers, Monday = 1. */
export const EVERY_DAY = '1234567'
export const WORKDAYS = '12345'

const DAY_MS = 86400000

export function addDays(day, count) {
  return new Date(Date.parse(`${day}T00:00:00Z`) + count * DAY_MS).toISOString().slice(0, 10)
}

export function daysBetween(from, to) {
  return Math.round((Date.parse(`${to}T00:00:00Z`) - Date.parse(`${from}T00:00:00Z`)) / DAY_MS)
}

// ── Repeating ──────────────────────────────────────────

export function weekdayOf(day) {
  return String((new Date(`${day}T00:00:00Z`).getUTCDay() + 6) % 7 + 1)
}

/** The first day on the rule, starting with `day` itself. */
export function firstOn(repeat, day) {
  let date = day
  while (!repeat.includes(weekdayOf(date))) date = addDays(date, 1)
  return date
}

/** The date after this one, or null when the repeat has ended. */
export function nextDate({ dueDate, repeat, repeatUntil }, today) {
  if (!repeat) return null
  const next = firstOn(repeat, addDays(dueDate > today ? dueDate : today, 1))
  return repeatUntil && next > repeatUntil ? null : next
}

export const repeatChoices = (day) => [EVERY_DAY, WORKDAYS, weekdayOf(day)]

const keepEnd = ({ dueDate, repeat, repeatUntil }) => (repeat && repeatUntil >= dueDate ? repeatUntil : null)

/** A schedule on another date. "Every Sunday" moved to a Monday becomes every Monday. No date, no time. */
export function withDate(schedule, dueDate) {
  if (!dueDate) return { dueDate: null, repeat: null, repeatUntil: null, startMinute: null }
  const { repeat } = schedule
  const next = { ...schedule, dueDate, repeat: repeat?.length === 1 ? weekdayOf(dueDate) : repeat }
  return { ...next, repeatUntil: keepEnd(next) }
}

/** A schedule on another rule; its date moves to the first day that fits. */
export function withRepeat(schedule, repeat) {
  const next = { ...schedule, repeat, dueDate: repeat ? firstOn(repeat, schedule.dueDate) : schedule.dueDate }
  return { ...next, repeatUntil: keepEnd(next) }
}

// ── Time of day ────────────────────────────────────────

const DAY_MINUTES = 1440
/** How long a task without an estimate is drawn on the calendar. */
export const DEFAULT_LENGTH = 30
const LENGTHS = [15, 30, 45, 60, 90, 120]

export const lengthOf = ({ minutes }) => minutes || DEFAULT_LENGTH

/** "14:30" from a time field as the minute of the day; null when empty or invalid. */
export function minuteOfClock(text) {
  const match = /^(\d{1,2}):(\d\d)$/.exec(text || '')
  const minute = match ? Number(match[1]) * 60 + Number(match[2]) : NaN
  return minute < DAY_MINUTES ? minute : null
}

/** Starting at `startMinute` the block must end by midnight; the length gives way. */
function fitted(schedule) {
  const room = DAY_MINUTES - schedule.startMinute
  return schedule.startMinute != null && lengthOf(schedule) > room ? { ...schedule, minutes: room } : schedule
}

/** A schedule starting at another time of day; null removes the time. */
export const withStart = (schedule, startMinute) => fitted({ ...schedule, startMinute })

/** A schedule with another length, kept inside the day. */
export const withLength = (schedule, minutes) => fitted({ ...schedule, minutes })

/** Lengths offered for the schedule: the usual ones that fit, plus its own. */
export function lengthChoices(schedule) {
  const room = schedule.startMinute == null ? DAY_MINUTES : DAY_MINUTES - schedule.startMinute
  const own = lengthOf(schedule)
  return [...new Set([...LENGTHS.filter((length) => length <= room), own])].sort((a, b) => a - b)
}

/** The learner's calendar day of an instant. */
export function localDayOf(value) {
  const at = new Date(value)
  return new Date(at.getTime() - at.getTimezoneOffset() * 60000).toISOString().slice(0, 10)
}

/** Six Monday-first weeks covering the month of `day`. */
export function monthGrid(day) {
  const first = `${day.slice(0, 7)}-01`
  const lead = (new Date(`${first}T00:00:00Z`).getUTCDay() + 6) % 7
  return Array.from({ length: 42 }, (_, index) => {
    const date = addDays(first, index - lead)
    return { date, inMonth: date.slice(0, 7) === day.slice(0, 7) }
  })
}

export function shiftMonth(day, count) {
  const [year, month] = day.split('-').map(Number)
  return new Date(Date.UTC(year, month - 1 + count, 1)).toISOString().slice(0, 10)
}

const open = (task) => task.status === 'open'

/** Pinned first, then the order the learner dragged them into. */
function compareTasks(a, b) {
  return Number(b.pinned) - Number(a.pinned)
    || a.position - b.position
    || a.id.localeCompare(b.id)
}

/** The group an open task belongs to in `view`, judged on its own; '' when the view leaves it out. */
function groupKey(task, view, today) {
  const { dueDate } = task
  const late = dueDate && dueDate < today
  if (view === 'today') return late ? 'overdue' : dueDate === today ? 'today' : ''
  if (view === 'week') return late ? 'overdue' : dueDate && dueDate <= addDays(today, 6) ? dueDate : ''
  if (task.listId !== view) return ''
  return late ? 'overdue' : 'open'
}

function closedInView(task, view, today) {
  if (open(task) || task.parentId) return false
  if (view === 'today') return localDayOf(task.closedAt) === today
  return view !== 'week' && task.listId === view
}

/**
 * Rows of `view` as ordered groups: `[{ key, rows: [{ task, depth, parent }] }]`.
 * A subtask sits under its parent, unless its own date puts it elsewhere.
 */
export function buildGroups(tasks, view, today) {
  const byId = new Map(tasks.map((task) => [task.id, task]))
  const groups = new Map()
  const children = new Map()
  const put = (key, row) => groups.set(key, [...(groups.get(key) || []), row])

  for (const task of tasks.filter(open).sort(compareTasks)) {
    const parent = byId.get(task.parentId)
    const parentGroup = parent && open(parent) ? groupKey(parent, view, today) : ''
    const own = !parent || task.dueDate ? groupKey(task, view, today) : ''
    if (parentGroup && (!own || own === parentGroup)) children.set(parent.id, [...(children.get(parent.id) || []), task])
    else if (own) put(own, { task, depth: 0, parent: parent || null })
  }

  const rank = { overdue: '0', today: '1', open: '1' }
  const ordered = [...groups].sort(([a], [b]) => (rank[a] || a).localeCompare(rank[b] || b)).map(([key, rows]) => ({
    key,
    rows: rows.flatMap((row) => [row, ...(children.get(row.task.id) || []).map((task) => ({ task, depth: 1, parent: row.task }))])
  }))
  const closed = tasks.filter((task) => closedInView(task, view, today))
    .sort((a, b) => b.closedAt.localeCompare(a.closedAt))
  if (closed.length) ordered.push({ key: 'closed', rows: closed.map((task) => ({ task, depth: 0, parent: null })) })
  return ordered
}

// ── Drag and drop ──────────────────────────────────────

/** How far a subtask sits to the right of its parent. Matches `.cl-row.is-child`. */
export const CHILD_INDENT = 26
const SNAP_IN = 18
const SNAP_OUT = 8

/** Leaning right snaps to the subtask level; it takes a clear move back left to let go. */
export function wantsNesting(travelled, nested) {
  return travelled >= (nested ? SNAP_OUT : SNAP_IN)
}

/** `rows` without a task and the subtasks that travel with it. */
export function withoutBlock(rows, id) {
  return rows.filter((row) => row.task.id !== id && !(row.depth && row.parent?.id === id))
}

/**
 * Where a drop at `gap` (before `rows[gap]`) really lands. A spot among
 * subtasks is always theirs; pinned tasks keep to the top of their level.
 * `rows` excludes the dragged block. Returns `{ gap, depth, parentId, anchor }`.
 */
export function resolveDrop({ rows, gap, task, nested, hasChildren }) {
  const childrenEnd = (from) => {
    let end = from
    while (rows[end]?.depth) end += 1
    return end
  }
  const hostAt = rows.slice(0, gap).findLastIndex((row) => !row.depth)
  const host = rows[hostAt]
  // One level only: a task with subtasks, or one that is a subtask itself, stays out.
  const nestable = Boolean(host) && !hasChildren && !host.task.parentId
  const depth = nestable && (nested || rows[gap]?.depth) ? 1 : 0
  const start = depth ? hostAt + 1 : 0
  const end = depth ? childrenEnd(start) : rows.length
  let pinnedEnd = start
  while (pinnedEnd < end && (rows[pinnedEnd].depth > depth || rows[pinnedEnd].task.pinned)) pinnedEnd += 1
  let at = Math.min(Math.max(gap, start), end)
  at = task.pinned ? Math.min(at, pinnedEnd) : Math.max(at, pinnedEnd)
  if (!depth) at = childrenEnd(at)

  const above = rows.slice(start, at).findLast((row) => row.depth === depth)
  const below = rows.slice(at, end).find((row) => row.depth === depth)
  const neighbour = above || below
  return {
    gap: at, depth, parentId: depth ? host.task.id : null,
    anchor: neighbour ? { id: neighbour.task.id, after: Boolean(above) } : null
  }
}

/** The checklist action for a drop into group `key` of `view`; the date changes only when the group asks for it. */
export function dropAction({ task, drop, key, view, today, rows }) {
  const patch = {}
  const parent = rows.find((row) => row.task.id === (drop.parentId || task.parentId))?.task
  if (drop.parentId !== task.parentId) patch.parentId = drop.parentId
  const placed = { ...task, listId: drop.parentId ? parent.listId : task.listId }
  const follows = drop.parentId && !task.dueDate
  if (!follows && groupKey(placed, view, today) !== key) {
    patch.dueDate = { overdue: parent?.dueDate, today, open: today }[key] || key
  }
  return { kind: 'move', id: task.id, patch, anchor: drop.anchor }
}

/** Open tasks a view leads with; nested subtasks are not counted twice. */
export function countOpen(tasks, view, today) {
  return buildGroups(tasks, view, today)
    .filter((group) => group.key !== 'closed')
    .reduce((sum, group) => sum + group.rows.filter((row) => !row.depth).length, 0)
}

/** Today's numbers for the overview card. */
export function dayProgress(tasks, today) {
  const rows = buildGroups(tasks, 'today', today).flatMap((group) => group.rows).filter((row) => !row.depth)
  const done = rows.filter((row) => row.task.status === 'done').length
  const left = rows.filter((row) => open(row.task))
  return {
    done,
    total: done + left.length,
    minutes: left.reduce((sum, row) => sum + (row.task.minutes || 0), 0)
  }
}

export function subtasksOf(tasks, id) {
  return tasks.filter((task) => task.parentId === id)
    .sort((a, b) => Number(open(b)) - Number(open(a)) || compareTasks(a, b))
}

/** Tasks `task` may be attached to: open, not a subtask, not itself. A parent cannot move down a level. */
export function parentCandidates(tasks, task, query = '') {
  if (tasks.some((other) => other.parentId === task.id)) return []
  const needle = query.trim().toLowerCase()
  return tasks
    .filter((other) => open(other) && !other.parentId && other.id !== task.id && other.id !== task.parentId
      && other.title.toLowerCase().includes(needle))
    .sort(compareTasks)
}

/** What a task typed into `view` starts with. */
export function draftFor(view, today) {
  return view === 'today' || view === 'week' ? { listId: 'inbox', dueDate: today } : { listId: view, dueDate: null }
}
