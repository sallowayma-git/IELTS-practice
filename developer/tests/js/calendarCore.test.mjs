import assert from 'node:assert/strict'
import { test } from 'node:test'
import { localDayOf } from '../../../apps/writing-vue/src/modules/checklist/checklistCore.js'
import {
  clock, daysIn, drawn, fit, isDay, itemsOn, layout, movedTo, patchFor, rangeOf, resized, sessionItems, taskItems, turnPage, closesByBack
} from '../../../apps/writing-vue/src/modules/calendar/calendarCore.js'

const TODAY = '2026-12-13' // a Sunday
const local = (day, hour, minute = 0) => {
  const [year, month, date] = day.split('-').map(Number)
  return new Date(year, month - 1, date, hour, minute).toISOString()
}
const task = (id, fields = {}) => ({
  id, title: id, listId: 'inbox', parentId: null, dueDate: TODAY, startMinute: null, minutes: null, repeat: null, repeatUntil: null,
  status: 'open', closedAt: null, position: 1, ...fields
})
const week = rangeOf('week', TODAY)
const only = (items) => (assert.equal(items.length, 1), items[0])

test('ranges: week starts on Monday, month is six full weeks, day is itself', () => {
  assert.deepEqual(rangeOf('day', TODAY), { from: TODAY, to: TODAY })
  assert.deepEqual(week, { from: '2026-12-07', to: '2026-12-13' })
  assert.deepEqual(rangeOf('week', '2026-12-07'), week)
  const month = rangeOf('month', TODAY)
  assert.deepEqual(month, { from: '2026-11-30', to: '2027-01-10' })
  assert.equal(daysIn(month).length, 42)
  assert.equal(daysIn(week).length, 7)
})

test('turning pages: a month, a week or a day at a time', () => {
  assert.equal(turnPage('month', '2026-12-13', 1), '2027-01-01')
  assert.equal(turnPage('month', '2026-01-31', -1), '2025-12-01')
  assert.equal(turnPage('week', TODAY, 1), '2026-12-20')
  assert.equal(turnPage('day', TODAY, -1), '2026-12-12')
})

test('tasks sit on their day; others are left out; length defaults to 30 and ends by midnight', () => {
  const rows = [
    task('in', { startMinute: 540, minutes: 60 }),
    task('plain', { startMinute: 600 }),
    task('late', { startMinute: 1430, minutes: 60 }),
    task('out', { dueDate: '2026-12-20' }),
    task('undated', { dueDate: null })
  ]
  const items = taskItems(rows, week, TODAY)
  assert.deepEqual(items.map((item) => item.task.id), ['in', 'plain', 'late'])
  assert.deepEqual(items.map((item) => [item.start, item.end]), [[540, 600], [600, 630], [1430, 1440]])
})

test('abandoned tasks are hidden; done undated tasks show on the day they were closed', () => {
  const rows = [
    task('gone', { status: 'abandoned' }),
    task('done', { dueDate: null, status: 'done', closedAt: local('2026-12-12', 10) }),
    task('open-undated', { dueDate: null })
  ]
  const item = only(taskItems(rows, week, TODAY))
  assert.equal(item.task.id, 'done')
  assert.equal(item.day, '2026-12-12')
  assert.equal(item.start, null)
})

test('repeating tasks: later rounds are ghosts that keep the time', () => {
  const daily = task('r', { dueDate: TODAY, repeat: '1234567', startMinute: 540, minutes: 30 })
  assert.equal(taskItems([daily], week, TODAY).filter((item) => item.ghost).length, 0)
  const next = taskItems([daily], rangeOf('week', '2026-12-14'), TODAY)
  assert.equal(next.length, 7)
  assert.ok(next.every((item) => item.ghost && item.start === 540 && item.end === 570))
  assert.equal(next[0].key, 'r@2026-12-14')
  assert.equal(next[0].task, daily)
})

test('repeat until ends the ghosts; weekly rule keeps its weekday', () => {
  const until = task('u', { repeat: '1234567', repeatUntil: '2026-12-16' })
  assert.deepEqual(taskItems([until], rangeOf('week', '2026-12-14'), TODAY).map((item) => item.day), ['2026-12-14', '2026-12-15', '2026-12-16'])
  const sundays = task('s', { repeat: '7' })
  assert.deepEqual(taskItems([sundays], rangeOf('month', '2026-12-13'), TODAY).filter((item) => item.ghost).map((item) => item.day), ['2026-12-20', '2026-12-27', '2027-01-03', '2027-01-10'])
})

test('an overdue repeating task is itself on its old day and ghosts start tomorrow', () => {
  const overdue = task('o', { dueDate: '2026-12-10', repeat: '1234567' })
  const items = taskItems([overdue], rangeOf('week', TODAY), TODAY)
  assert.deepEqual(items.map((item) => [item.day, item.ghost]), [['2026-12-10', false]])
  const after = taskItems([overdue], rangeOf('week', '2026-12-14'), TODAY)
  assert.equal(after.length, 7)
  assert.ok(after.every((item) => item.ghost))
})

test('closed repeating rounds leave no ghosts', () => {
  assert.equal(taskItems([task('c', { repeat: '1234567', status: 'done', closedAt: local(TODAY, 8) })], rangeOf('week', '2026-12-14'), TODAY).length, 0)
})

test('practice is cut at midnight; the day before keeps its share', () => {
  const night = { id: 'n', start: local('2026-12-12', 23, 30), end: local(TODAY, 0, 20) }
  const items = sessionItems([night], week)
  assert.deepEqual(items.map((item) => [item.day, item.start, item.end]), [['2026-12-12', 1410, 1440], [TODAY, 0, 20]])
  const clipped = sessionItems([night], { from: TODAY, to: TODAY })
  assert.deepEqual(clipped.map((item) => item.day), [TODAY])
})

test('practice ending exactly at midnight does not leave an empty block on the next day', () => {
  const items = sessionItems([{ id: 'm', start: local('2026-12-12', 23, 0), end: local(TODAY, 0, 0) }], week)
  assert.deepEqual(items.map((item) => [item.day, item.start, item.end]), [['2026-12-12', 1380, 1440]])
})

test('LAN calendar uses the desktop zone for each practice, including DST and a local midnight', () => {
  globalThis.window = { __LAN_MODE__: true, __LAN_TIME_ZONE__: 'America/New_York' }
  try {
    const range = rangeOf('month', '2026-03-08')
    assert.equal(localDayOf('2026-03-08T04:30:00Z'), '2026-03-07')
    assert.equal(localDayOf('2026-03-09T04:30:00Z'), '2026-03-09')
    const rows = sessionItems([
      { id: 'early', end: '2026-03-08T04:30:00Z' },
      { id: 'late', end: '2026-03-09T04:30:00Z' },
      { id: 'stop', start: '2026-03-10T03:55:00Z', end: '2026-03-10T04:00:00Z' },
      { id: 'after', end: '2026-03-10T04:00:00.001Z' }
    ], range)
    assert.deepEqual(rows.map(row => [row.day, row.start, row.end]), [
      ['2026-03-07', 1410, 1410], ['2026-03-09', 30, 30],
      ['2026-03-09', 1435, 1440], ['2026-03-10', 0, 0]
    ])
    window.__LAN_TIME_ZONE__ = 'unavailable'
    assert.equal(only(sessionItems([{ id: 'fallback', end: local(TODAY, 9) }], week)).start, 540)
  } finally {
    delete globalThis.window
  }
})

test('word answers in the first minute of a day keep their score block in every view', () => {
  const midnight = Date.parse(local(TODAY, 0))
  const answers = {
    id: 'words', score: '1/2',
    start: new Date(midnight + 10000).toISOString(), end: new Date(midnight + 50000).toISOString()
  }
  for (const view of ['day', 'week', 'month']) {
    const item = only(sessionItems([answers], rangeOf(view, TODAY)))
    assert.deepEqual([item.day, item.start, item.session.score], [TODAY, 0, '1/2'])
  }
})

test('practice without a start is a point at its end', () => {
  const item = only(sessionItems([{ id: 'p', start: null, end: local(TODAY, 15, 5) }], week))
  assert.equal(item.point, true)
  assert.deepEqual([item.start, item.end], [905, 905])
  assert.deepEqual(sessionItems([{ id: 'x', start: null, end: local('2026-12-30', 9) }], week), [])
})

test('itemsOn: untimed first, then by time', () => {
  const rows = [task('b', { startMinute: 600 }), task('a', { startMinute: 540 }), task('z')]
  assert.deepEqual(itemsOn(taskItems(rows, week, TODAY), TODAY).map((item) => item.task.id), ['z', 'a', 'b'])
})

const block = (key, start, end) => ({ key, start, end })
const columns = (items) => layout(items).map((box) => [box.item.key, box.column, box.columns])

test('layout: three at once share the width', () => {
  assert.deepEqual(columns([block('a', 600, 660), block('b', 600, 660), block('c', 615, 645)]), [['a', 0, 3], ['b', 1, 3], ['c', 2, 3]])
})

test('layout: adjacent blocks do not overlap', () => {
  assert.deepEqual(columns([block('a', 540, 600), block('b', 600, 660)]), [['a', 0, 1], ['b', 0, 1]])
})

test('layout: a chain reuses the free column, one cluster', () => {
  assert.deepEqual(columns([block('a', 540, 660), block('b', 600, 720), block('c', 660, 780)]), [['a', 0, 2], ['b', 1, 2], ['c', 0, 2]])
})

test('layout: a separate block after a cluster is full width again', () => {
  assert.deepEqual(columns([block('a', 540, 600), block('b', 540, 600), block('c', 700, 760)]), [['a', 0, 2], ['b', 1, 2], ['c', 0, 1]])
})

test('layout: short blocks are drawn tall enough, so near ones sit side by side', () => {
  const boxes = layout([block('a', 600, 605), block('b', 610, 615)])
  assert.ok(boxes.every((box) => box.bottom - box.top >= 24))
  assert.deepEqual(boxes.map((box) => box.columns), [2, 2])
  assert.deepEqual(columns([block('late', 1438, 1440)]).length, 1)
  assert.ok(layout([block('late', 1438, 1440)])[0].bottom <= 1440 + 24)
  assert.equal(layout([block('late', 1438, 1440)])[0].top, 1416)
})

test('layout ignores items without a time', () => {
  assert.deepEqual(layout([block('u', null, null), block('a', 60, 90)]).map((box) => box.item.key), ['a'])
})

const timed = (fields = {}) => only(taskItems([task('t', { startMinute: 540, minutes: 60, ...fields })], week, TODAY))

test('moving snaps to 15 minutes and stays inside the day', () => {
  const item = timed()
  assert.equal(movedTo(item, TODAY, 607).start, 600)
  assert.equal(movedTo(item, TODAY, 608).start, 615)
  assert.equal(movedTo(item, TODAY, -90).start, 0)
  const bottom = movedTo(item, TODAY, 5000)
  assert.deepEqual([bottom.start, bottom.end], [1380, 1440])
  assert.equal(movedTo(item, '2026-12-09', 600).day, '2026-12-09')
  assert.deepEqual([movedTo(item, TODAY, null).start, movedTo(item, TODAY, null).end], [null, null])
})

test('an untimed task dropped on the hours gets its length', () => {
  const item = only(taskItems([task('u', { minutes: 20 })], week, TODAY))
  const landed = movedTo(item, TODAY, 600)
  assert.deepEqual([landed.start, landed.end], [600, 620])
  const plain = only(taskItems([task('v')], week, TODAY))
  assert.equal(movedTo(plain, TODAY, 600).end, 630)
})

test('resizing: edges snap, keep one slot, and stop at midnight', () => {
  const item = timed()
  assert.equal(resized(item, 'end', 659).end, 660)
  assert.equal(resized(item, 'end', 541).end, 555)
  assert.equal(resized(item, 'end', 9999).end, 1140)
  assert.equal(resized(item, 'start', 0).start, 0)
  assert.equal(resized(item, 'start', 590).start, 585)
  assert.equal(resized(item, 'start', 9999).start, 585)
  const late = timed({ startMinute: 1380 })
  assert.equal(resized(late, 'end', 9999).end, 1440)
  assert.equal(resized(timed({ startMinute: 300, minutes: 600 }), 'start', 0).start, 300)
})

test('drawing a slot rounds outwards to 15 minutes, either direction', () => {
  assert.deepEqual(drawn(100, 160), { start: 90, end: 165 })
  assert.deepEqual(drawn(160, 100), { start: 90, end: 165 })
  assert.deepEqual(drawn(100, 100), { start: 90, end: 105 })
  assert.deepEqual(drawn(1439, 1439), { start: 1425, end: 1440 })
  assert.deepEqual(drawn(-30, 20), { start: 0, end: 30 })
  assert.equal(drawn(0, 1440).end, 600)
})

test('patchFor: only what changed', () => {
  const item = timed()
  assert.deepEqual(patchFor(item, item), {})
  assert.deepEqual(patchFor(item, { ...item, start: 600, end: 660 }), { startMinute: 600 })
  assert.deepEqual(patchFor(item, { ...item, end: 630 }), { minutes: 90 })
  assert.deepEqual(patchFor(item, { ...item, start: 525, end: 600 }), { startMinute: 525, minutes: 75 })
  assert.deepEqual(patchFor(item, movedTo(item, TODAY, null)), { startMinute: null })
  const other = patchFor(item, { ...item, day: '2026-12-09' })
  assert.equal(other.dueDate, '2026-12-09')
  assert.equal('startMinute' in other, false)
  assert.equal('minutes' in other, false)
})

test('patchFor: length and start together; default length is not stored', () => {
  const item = timed()
  assert.deepEqual(patchFor(item, { ...item, start: 510, end: 540 }), { startMinute: 510, minutes: 30 })
  const plain = timed({ minutes: null })
  assert.deepEqual(patchFor(plain, { ...plain, start: 600, end: 630 }), { startMinute: 600 })
  const untimed = only(taskItems([task('n')], week, TODAY))
  assert.deepEqual(patchFor(untimed, movedTo(untimed, TODAY, 600)), { startMinute: 600 })
})

test('patchFor: a task without a day gets one', () => {
  const waiting = { key: 'w', kind: 'task', day: null, start: null, end: null, ghost: false, task: task('w', { dueDate: null }) }
  assert.equal(patchFor(waiting, { ...waiting, day: TODAY }).dueDate, TODAY)
  assert.deepEqual(patchFor(waiting, waiting), {})
})

test('patchFor: a weekly task moved to another weekday follows it', () => {
  const sunday = only(taskItems([task('w', { repeat: '7', repeatUntil: '2027-03-01' })], week, TODAY))
  const patch = patchFor(sunday, { ...sunday, day: '2026-12-15' })
  assert.deepEqual(patch, { dueDate: '2026-12-15', repeat: '2', repeatUntil: '2027-03-01' })
  const daily = only(taskItems([task('d', { repeat: '12345' })], week, TODAY))
  assert.equal(patchFor(daily, { ...daily, day: '2026-12-15' }).repeat, '12345')
})

test('fit: the last row makes way for "N more"', () => {
  assert.deepEqual(fit([1, 2, 3], 3), { shown: [1, 2, 3], more: 0 })
  assert.deepEqual(fit([1, 2, 3, 4, 5], 3), { shown: [1, 2], more: 3 })
  assert.deepEqual(fit([1, 2], 3), { shown: [1, 2], more: 0 })
  assert.equal(fit([1, 2, 3, 4], Infinity).more, 0)
})

test('only a real day is a day', () => {
  assert.equal(isDay('2026-12-13'), true)
  for (const text of ['2026-02-30', '2026-99-99', '13', undefined]) assert.equal(isDay(text), false)
})

test('clock', () => {
  assert.equal(clock(0), '00:00')
  assert.equal(clock(905), '15:05')
  assert.equal(clock(1440), '24:00')
})

test('closing returns to the page that opened the calendar, never to another calendar', () => {
  for (const from of ['/', '/history', '/history?section=review&activity=reading', '/checklist']) {
    assert.equal(closesByBack(from), true, from)
  }
  // A deep link has no previous entry in this app; another calendar would look like nothing closed.
  for (const from of [null, undefined, '/history?calendar=month', '/checklist?list=1&calendar=day&date=2026-08-11']) {
    assert.equal(closesByBack(from), false, String(from))
  }
})
