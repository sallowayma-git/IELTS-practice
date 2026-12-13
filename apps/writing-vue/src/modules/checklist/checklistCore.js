// Pure checklist rules: which tasks a view shows, in what groups and order.
// No Vue or Tauri imports so node:test can load it.

/** Built-in lists with a practice page behind them. */
export const PRACTICE_LISTS = Object.freeze(['reading', 'listening', 'writing', 'speaking', 'vocabulary'])
/** Lists whose submissions can complete a task. Speaking has none. */
export const AUTO_CHECK_LISTS = Object.freeze(['reading', 'listening', 'writing', 'vocabulary'])
export const LIST_COLORS = Object.freeze(['cobalt', 'vermilion', 'grass', 'mustard', 'pink', 'sky', 'olive', 'stone'])
/** Highest first, as the flags are drawn. */
export const PRIORITIES = Object.freeze([3, 2, 1, 0])
export const REPEATS = Object.freeze(['daily', 'weekdays', 'weekly'])

const DAY_MS = 86400000

export function addDays(day, count) {
  return new Date(Date.parse(`${day}T00:00:00Z`) + count * DAY_MS).toISOString().slice(0, 10)
}

export function daysBetween(from, to) {
  return Math.round((Date.parse(`${to}T00:00:00Z`) - Date.parse(`${from}T00:00:00Z`)) / DAY_MS)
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

function compareTasks(a, b) {
  return Number(b.pinned) - Number(a.pinned)
    || b.priority - a.priority
    || (a.dueDate || '9999').localeCompare(b.dueDate || '9999')
    || a.createdAt.localeCompare(b.createdAt)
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
