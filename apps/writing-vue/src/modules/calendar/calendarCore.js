// Pure calendar rules: which days a view spans, what lands on them, and where
// a drag ends up. No Vue or Tauri imports so node:test can load it.
// Times are minutes of the learner's local day; `start: null` means no time.
import { addDays, lengthOf, monthGrid, nextDate, shiftMonth, weekdayOf, withDate } from '../checklist/checklistCore.js'
import { practiceDay, practiceTime } from '../../utils/practice-day.js'

export const VIEWS = Object.freeze(['month', 'week', 'day'])
export const DAY_MINUTES = 1440
export const SLOT = 15
const LONGEST = 600
/** Shorter blocks are still drawn this tall, so their title can be read. */
const MIN_SPAN = 24

// ── Days ───────────────────────────────────────────────

/** A real calendar day, not just digits in the right places. */
export function isDay(text) {
  const at = /^\d{4}-\d\d-\d\d$/.test(text) ? Date.parse(`${text}T00:00:00Z`) : NaN
  return !Number.isNaN(at) && new Date(at).toISOString().slice(0, 10) === text
}

/** First and last day `view` shows around `date`. Weeks start on Monday. */
export function rangeOf(view, date) {
  if (view === 'day') return { from: date, to: date }
  if (view === 'week') {
    const from = addDays(date, 1 - Number(weekdayOf(date)))
    return { from, to: addDays(from, 6) }
  }
  const grid = monthGrid(date)
  return { from: grid[0].date, to: grid.at(-1).date }
}

export function daysIn({ from, to }) {
  const days = []
  for (let day = from; day <= to; day = addDays(day, 1)) days.push(day)
  return days
}

/** The date one page earlier or later. */
export function turnPage(view, date, count) {
  return view === 'month' ? shiftMonth(date, count) : addDays(date, count * (view === 'week' ? 7 : 1))
}

export function clock(minute) {
  const pad = (value) => String(value).padStart(2, '0')
  return `${pad(Math.floor(minute / 60))}:${pad(minute % 60)}`
}

// ── Items ──────────────────────────────────────────────

function taskItem(task, day, ghost) {
  const start = task.startMinute ?? null
  const end = start === null ? null : Math.min(DAY_MINUTES, start + lengthOf(task))
  return { key: ghost ? `${task.id}@${day}` : task.id, kind: 'task', day, start, end, ghost, task }
}

/**
 * Tasks on their planned day; one without a date sits on the day it was
 * finished. Later rounds of a repeating task are `ghost` items.
 */
export function taskItems(tasks, { from, to }, today) {
  const items = []
  for (const task of tasks) {
    const day = task.dueDate || (task.closedAt && practiceDay(task.closedAt))
    if (!day || task.status === 'abandoned') continue
    if (day >= from && day <= to) items.push(taskItem(task, day, false))
    if (!task.repeat || task.status !== 'open') continue
    let next = nextDate(task, today)
    while (next && next <= to) {
      if (next >= from) items.push(taskItem(task, next, true))
      next = nextDate({ ...task, dueDate: next }, next)
    }
  }
  return items
}

/** Practice as it happened, cut at midnight. Without a start only its end is marked. */
export function sessionItems(sessions, { from, to }) {
  const items = []
  for (const session of sessions) {
    const end = new Date(session.end)
    const finish = practiceTime(end)
    const start = session.start ? practiceTime(session.start) : finish
    if (!start || !finish) continue
    const firstDay = start.day
    const lastDay = finish.day
    for (let day = firstDay; day <= lastDay; day = addDays(day, 1)) {
      const first = day === firstDay ? start.minute : 0
      const last = day === lastDay ? finish.minute : DAY_MINUTES
      if (day < from || day > to || (day !== firstDay && last === 0 && !end.getSeconds() && !end.getMilliseconds())) continue
      items.push({ key: `${session.id}@${day}`, kind: 'practice', day, start: first, end: last, point: !session.start, session })
    }
  }
  return items
}

const byTime = (a, b) => (a.start ?? -1) - (b.start ?? -1) || (b.end ?? 0) - (a.end ?? 0) || a.key.localeCompare(b.key)

export function itemsOn(items, day) {
  return items.filter((item) => item.day === day).sort(byTime)
}

/** At most `room` rows; when some do not fit, the last row makes way for "N more". */
export function fit(items, room) {
  const shown = items.length > room ? items.slice(0, room - 1) : items
  return { shown, more: items.length - shown.length }
}

/** Timed items of one column side by side where they overlap: adds `top`, `bottom`, `column`, `columns`. */
export function layout(items) {
  const placed = []
  let cluster = []
  const settle = () => {
    const columns = Math.max(0, ...cluster.map((box) => box.column)) + 1
    for (const box of cluster) box.columns = columns
    cluster = []
  }
  for (const item of items.filter((row) => row.start !== null).sort(byTime)) {
    const top = Math.min(item.start, DAY_MINUTES - MIN_SPAN)
    const box = { item, top, bottom: Math.max(item.end, top + MIN_SPAN), column: 0, columns: 1 }
    if (!cluster.some((other) => other.bottom > top)) settle()
    const taken = new Set(cluster.filter((other) => other.bottom > top).map((other) => other.column))
    while (taken.has(box.column)) box.column += 1
    cluster.push(box)
    placed.push(box)
  }
  settle()
  return placed
}

// ── Dragging ───────────────────────────────────────────

const snap = (minute) => Math.round(minute / SLOT) * SLOT
const clamp = (value, low, high) => Math.min(high, Math.max(low, value))

/** `item` on another day; `minute` is its new start, null for "no time". */
export function movedTo(item, day, minute) {
  if (minute === null) return { ...item, day, start: null, end: null }
  const span = item.start === null ? lengthOf(item.task) : item.end - item.start
  const start = clamp(snap(minute), 0, DAY_MINUTES - Math.ceil(span / SLOT) * SLOT)
  return { ...item, day, start, end: start + span }
}

export function resized(item, edge, minute) {
  const at = snap(minute)
  if (edge === 'start') return { ...item, start: clamp(at, Math.max(0, item.end - LONGEST), item.end - SLOT) }
  return { ...item, end: clamp(at, item.start + SLOT, Math.min(DAY_MINUTES, item.start + LONGEST)) }
}

/** The slot between where a press began and where it is now. */
export function drawn(from, to) {
  const low = Math.floor(Math.min(from, to) / SLOT) * SLOT
  const high = Math.ceil(Math.max(from, to) / SLOT) * SLOT
  const start = clamp(low, 0, DAY_MINUTES - SLOT)
  return { start, end: clamp(high, start + SLOT, Math.min(DAY_MINUTES, start + LONGEST)) }
}

/** What saving a dragged item changes on its task. */
export function patchFor(before, after) {
  const { task } = before
  const patch = {}
  if (after.day !== (task.dueDate ?? null)) Object.assign(patch, withDate({ repeat: task.repeat, repeatUntil: task.repeatUntil }, after.day))
  if (after.start !== (task.startMinute ?? null)) patch.startMinute = after.start
  const span = after.start === null ? null : after.end - after.start
  if (before.start !== null && span !== null && span !== before.end - before.start) patch.minutes = span
  return patch
}

/** Where a day's monster sits in its header: scattered, yet the same spot every time. */
export function moodSpot(day) {
  let seed = 7
  for (const char of day) seed = Math.imul(seed ^ char.charCodeAt(0), 16777619) >>> 0
  // Neighbouring dates differ in one digit; stir until that changes every part.
  for (const shift of [15, 13, 16]) seed = Math.imul(seed ^ (seed >>> shift), 2246822519) >>> 0
  const part = (shift) => ((seed >>> shift) & 255) / 255
  return { right: part(3) > 0.5, style: { '--mood-x': part(8).toFixed(2), '--mood-y': part(16).toFixed(2), '--mood-turn': `${Math.round(part(24) * 24 - 12)}deg` } }
}

/**
 * Closing returns to where the calendar was opened from: the previous entry of
 * this app. A reload keeps that entry; a deep link has none. Views and dates
 * replace the address, so they never put a calendar there.
 */
export const closesByBack = (back) => typeof back === 'string' && !/[?&]calendar=/.test(back)
