import assert from 'node:assert/strict'
import { test } from 'node:test'
import {
  groupProgress, groupsFor, indexTasks, openCounts,
  addDays, buildGroups, dropAction, nextDate, resolveDrop, withDate, withRepeat, wantsNesting, withoutBlock, countOpen, dayProgress, daysBetween, draftFor, lengthChoices, lengthOf, minuteOfClock, monthGrid, parentCandidates, shiftMonth, subtasksOf, withLength, withStart
} from '../../../apps/writing-vue/src/modules/checklist/checklistCore.js'

const TODAY = '2026-12-13'
let count = 0
const task = (title, fields = {}) => ({
  id: title, title, listId: 'inbox', parentId: null, dueDate: null, priority: 0, pinned: false, minutes: null,
  status: 'open', closedAt: null, position: count++, ...fields
})
const shape = (groups) => groups.map(({ key, rows }) => [key, rows.map((row) => `${'  '.repeat(row.depth)}${row.task.title}`)])

test('today shows what is late, due and closed today, and nothing else', () => {
  const tasks = [
    task('late', { dueDate: '2026-12-10' }),
    task('plain', { dueDate: TODAY }),
    task('urgent', { dueDate: TODAY, priority: 3 }),
    task('pinned', { dueDate: TODAY, pinned: true }),
    task('tomorrow', { dueDate: '2026-12-14' }),
    task('someday'),
    task('done now', { status: 'done', closedAt: new Date(`${TODAY}T10:00:00`).toISOString() }),
    task('done before', { status: 'done', closedAt: new Date('2026-12-12T10:00:00').toISOString() })
  ]
  assert.deepEqual(shape(buildGroups(tasks, 'today', TODAY)), [
    ['overdue', ['late']], ['today', ['pinned', 'plain', 'urgent']], ['closed', ['done now']]
  ])
  assert.equal(countOpen(tasks, 'today', TODAY), 4)
  assert.deepEqual(dayProgress(tasks, TODAY), { done: 1, total: 5, minutes: 0 })
})

test('the week runs from today for seven days, one group a day', () => {
  const tasks = [
    task('day 7', { dueDate: addDays(TODAY, 6) }),
    task('day 8', { dueDate: addDays(TODAY, 7) }),
    task('first', { dueDate: TODAY }),
    task('late', { dueDate: '2026-11-30' })
  ]
  assert.deepEqual(buildGroups(tasks, 'week', TODAY).map((group) => group.key), ['overdue', TODAY, '2026-12-19'])
})

test('a list shows its own open and closed tasks', () => {
  const tasks = [
    task('read', { listId: 'reading' }),
    task('late', { listId: 'reading', dueDate: '2026-12-01' }),
    task('other', { listId: 'writing' }),
    task('finished', { listId: 'reading', status: 'done', closedAt: '2026-12-09T00:00:00Z' })
  ]
  assert.deepEqual(shape(buildGroups(tasks, 'reading', TODAY)), [['overdue', ['late']], ['open', ['read']], ['closed', ['finished']]])
})

test('a subtask stays under its parent unless its own date moves it', () => {
  const tasks = [
    task('parent', { dueDate: '2026-12-14' }),
    task('undated', { parentId: 'parent' }),
    task('early', { parentId: 'parent', dueDate: TODAY })
  ]
  const groups = buildGroups(tasks, 'week', TODAY)
  assert.deepEqual(shape(groups), [[TODAY, ['early']], ['2026-12-14', ['parent', '  undated']]])
  assert.equal(groups[0].rows[0].parent.title, 'parent')
  assert.equal(countOpen(tasks, 'week', TODAY), 2)
  assert.deepEqual(shape(buildGroups(tasks, 'today', TODAY)), [['today', ['early']]])
  assert.deepEqual(subtasksOf(tasks, 'parent').map((row) => row.id), ['undated', 'early'])
})

test('a parent may be any open top-level task, and a task with subtasks stays on top', () => {
  const tasks = [task('a'), task('b'), task('child', { parentId: 'a' }), task('closed', { status: 'done', closedAt: '2026-12-13T00:00:00Z' })]
  assert.deepEqual(parentCandidates(tasks, tasks[1]).map((row) => row.id), ['a'])
  assert.deepEqual(parentCandidates(tasks, tasks[2]).map((row) => row.id), ['b'])
  assert.deepEqual(parentCandidates(tasks, tasks[0]), [])
  assert.deepEqual(parentCandidates(tasks, tasks[1], 'zzz'), [])
})

test('one snapshot serves progress, list counts and cross-group children with the original ordering', () => {
  const tomorrow = addDays(TODAY, 1)
  const rows = [
    task('dated', { parentId: 'parent', dueDate: tomorrow, minutes: 60 }),
    task('finished', { parentId: 'parent', status: 'done', closedAt: TODAY }),
    task('abandoned', { parentId: 'parent', status: 'abandoned', closedAt: TODAY }),
    task('plain', { parentId: 'parent' }),
    task('pinned child', { parentId: 'parent', pinned: true }),
    task('parent', { dueDate: TODAY, minutes: 15 }),
    task('late', { dueDate: addDays(TODAY, -1), listId: 'writing', minutes: 30 }),
    task('closed', { status: 'done', closedAt: new Date(TODAY + 'T10:00').toISOString() }),
    task('dropped', { status: 'abandoned', closedAt: new Date(TODAY + 'T11:00').toISOString() })
  ]
  const index = indexTasks(rows)
  const family = index.byParent.get('parent')
  assert.equal(family.closed, 2)
  assert.deepEqual(family.tasks.map((row) => row.id), ['pinned child', 'dated', 'plain', 'finished', 'abandoned'])
  const today = groupsFor(index, 'today', TODAY)
  assert.deepEqual(shape(today), [
    ['overdue', ['late']], ['today', ['parent', '  pinned child', '  dated', '  plain']], ['closed', ['dropped', 'closed']]
  ])
  assert.deepEqual(groupProgress(today), { done: 1, total: 3, minutes: 45 })
  assert.deepEqual(shape(groupsFor(index, 'week', TODAY)), [
    ['overdue', ['late']], [TODAY, ['parent', '  pinned child', '  plain']], [tomorrow, ['dated']]
  ])
  const counts = openCounts(index, TODAY)
  for (const [view, expected] of [['today', 2], ['week', 3], ['inbox', 1], ['writing', 1], ['reading', 0]]) {
    const groups = groupsFor(index, view, TODAY)
    assert.equal(counts.get(view) || 0, expected)
    assert.equal(groups.filter(({ key }) => key !== 'closed').reduce((sum, group) => sum + group.count, 0), expected)
    for (const group of groups) assert.equal(group.count, group.rows.filter((row) => !row.depth).length)
  }
  assert.equal(rows[0].id, 'dated', 'sorting does not mutate the snapshot')
})

test('large groups and large sibling sets read parent ids a bounded number of times', () => {
  for (const size of [100, 1000, 5000]) {
    for (const siblings of [false, true]) {
      let reads = 0
      const tasks = Array.from({ length: size }, (_, i) => Object.defineProperty(
        task('task-' + i, { dueDate: TODAY }), 'parentId',
        { get() { reads++; return siblings && i ? 'task-0' : null } }
      ))
      const index = indexTasks(tasks)
      const [group] = groupsFor(index, 'today', TODAY)
      assert.equal(group.rows.length, size)
      assert.equal(openCounts(index, TODAY).get('today'), siblings ? 1 : size)
      assert.equal(index.byParent.get('task-0')?.tasks.length || 0, siblings ? size - 1 : 0)
      assert.ok(reads <= size * 10, `${size} tasks needed ${reads} parent lookups`)
    }
  }
})

test('leaning right snaps in, and it takes a clear move back to let go', () => {
  assert.deepEqual([17, 18].map((x) => wantsNesting(x, false)), [false, true])
  assert.deepEqual([8, 7].map((x) => wantsNesting(x, true)), [true, false])
})

// Rows A, its subtasks a1 a2, B; X is dragged in from elsewhere.
const A = task('A')
const a1 = task('a1', { parentId: 'A' })
const a2 = task('a2', { parentId: 'A' })
const B = task('B')
const ROWS = [[A, 0], [a1, 1], [a2, 1], [B, 0]].map(([item, depth]) => ({ task: item, depth, parent: depth ? A : null }))
const land = (gap, nested, fields = {}) => {
  const { hasChildren = false, rows = ROWS, ...own } = fields
  const drop = resolveDrop({ rows, gap, nested, hasChildren, task: task('X', own) })
  return [drop.gap, drop.parentId, drop.anchor && `${drop.anchor.after ? 'after' : 'before'} ${drop.anchor.id}`]
}

test('a drop lands on the level the pointer leans to', () => {
  assert.deepEqual(land(0, true), [0, null, 'before A'])
  assert.deepEqual(land(1, false), [1, 'A', 'before a1'], 'between a parent and its subtasks')
  assert.deepEqual(land(2, false), [2, 'A', 'after a1'])
  assert.deepEqual(land(3, false), [3, null, 'after A'])
  assert.deepEqual(land(3, true), [3, 'A', 'after a2'])
  assert.deepEqual(land(4, true), [4, 'B', null], 'the first subtask has no neighbour')
  assert.deepEqual(land(0, true, { rows: [] }), [0, null, null])
})

test('a task with subtasks, or a lone subtask, never gains a second level', () => {
  assert.deepEqual(land(2, true, { hasChildren: true }), [3, null, 'after A'])
  const lone = [{ task: a1, depth: 0, parent: A }]
  assert.deepEqual(land(1, true, { rows: lone }), [1, null, 'after a1'])
})

test('pinned tasks stay on top of their level', () => {
  const rows = [{ task: task('P', { pinned: true }), depth: 0 }, ...ROWS]
  assert.deepEqual(land(0, false, { rows }), [1, null, 'after P'])
  assert.deepEqual(land(5, false, { rows, pinned: true }), [1, null, 'after P'])
})

test('the dragged block leaves the list as one piece', () => {
  assert.deepEqual(withoutBlock(ROWS, 'A').map((row) => row.task.id), ['B'])
  assert.deepEqual(withoutBlock(ROWS, 'a1').map((row) => row.task.id), ['A', 'a2', 'B'])
})

test('a drop changes the date only when the group asks for it', () => {
  const drop = (parentId = null) => ({ parentId, anchor: null })
  const patch = (item, key, view, parentId) => dropAction({ task: item, drop: drop(parentId), key, view, today: TODAY, rows: ROWS }).patch
  assert.deepEqual(patch(task('x', { dueDate: TODAY }), 'today', 'today'), {})
  assert.deepEqual(patch(task('x', { dueDate: '2026-12-01' }), 'today', 'today'), { dueDate: TODAY })
  assert.deepEqual(patch(task('x', { dueDate: TODAY }), '2026-12-15', 'week'), { dueDate: '2026-12-15' })
  assert.deepEqual(patch(a1, 'today', 'today'), { parentId: null, dueDate: TODAY }, 'a detached subtask stays in view')
  assert.deepEqual(patch(a1, 'open', 'inbox'), { parentId: null })
  assert.deepEqual(patch(task('x'), 'open', 'inbox', 'A'), { parentId: 'A' })
})

test('a repeat returns on its weekdays until its last day', () => {
  // 2026-12-13 is a Sunday.
  const next = (repeat, dueDate, repeatUntil = null) => nextDate({ dueDate, repeat, repeatUntil }, TODAY)
  assert.equal(next('1234567', '2026-12-08'), '2026-12-14')
  assert.equal(next('12345', '2026-12-18'), '2026-12-21')
  assert.equal(next('135', TODAY), '2026-12-14')
  assert.equal(next('7', TODAY, '2026-12-19'), null)
  assert.equal(next('7', TODAY, '2026-12-20'), '2026-12-20')
  assert.equal(next(null, TODAY), null)
})

test('date, rule and end stay consistent while picking', () => {
  const plan = { dueDate: TODAY, repeat: null, repeatUntil: null }
  assert.deepEqual(withRepeat(plan, '12345'), { dueDate: '2026-12-14', repeat: '12345', repeatUntil: null })
  const weekly = { dueDate: TODAY, repeat: '7', repeatUntil: '2026-12-31' }
  assert.deepEqual(withDate(weekly, '2026-12-15'), { dueDate: '2026-12-15', repeat: '2', repeatUntil: '2026-12-31' })
  assert.equal(withDate(weekly, '2027-01-03').repeatUntil, null, 'a date past the end drops the end')
  assert.deepEqual(withRepeat(weekly, null), plan)
  assert.deepEqual(withDate(weekly, null), { dueDate: null, repeat: null, repeatUntil: null, startMinute: null })
})

test('a new task takes the day or the list it is typed into', () => {
  assert.deepEqual(draftFor('today', TODAY), { listId: 'inbox', dueDate: TODAY })
  assert.deepEqual(draftFor('reading', TODAY), { listId: 'reading', dueDate: null })
})

test('calendar arithmetic crosses months and years', () => {
  assert.equal(addDays('2026-12-31', 1), '2027-01-01')
  assert.equal(daysBetween('2026-12-31', '2027-01-02'), 2)
  assert.equal(shiftMonth('2026-12-31', 1), '2027-01-01')
  assert.equal(shiftMonth('2027-01-15', -1), '2026-12-01')
  const grid = monthGrid('2026-12-13')
  assert.equal(grid.length, 42)
  assert.deepEqual([grid[0], grid[1]], [{ date: '2026-11-30', inMonth: false }, { date: '2026-12-01', inMonth: true }])
})

test('a time of day needs a date, and moving the date keeps it', () => {
  const planned = { dueDate: TODAY, repeat: null, repeatUntil: null, startMinute: 14 * 60, minutes: 45 }
  assert.deepEqual(withDate(planned, null), { dueDate: null, repeat: null, repeatUntil: null, startMinute: null })
  const moved = withDate(planned, addDays(TODAY, 1))
  assert.equal(moved.startMinute, 840)
  assert.equal(moved.minutes, 45)
})

test('a block never runs past midnight', () => {
  assert.equal(minuteOfClock('14:30'), 870)
  assert.equal(minuteOfClock('00:00'), 0)
  assert.equal(minuteOfClock(''), null)
  assert.equal(minuteOfClock('24:00'), null)
  assert.equal(lengthOf({ minutes: null }), 30)
  assert.equal(withStart({ minutes: 120 }, 23 * 60).minutes, 60)
  assert.equal(withStart({ minutes: null }, 23 * 60 + 50).minutes, 10)
  assert.equal(withStart({ minutes: 60 }, 8 * 60).minutes, 60)
  assert.equal(withStart({ minutes: 60, startMinute: 480 }, null).startMinute, null)
  assert.equal(withLength({ startMinute: 23 * 60 }, 90).minutes, 60)
  assert.equal(withLength({ startMinute: null }, 90).minutes, 90)
})

test('the length choices fit the day and include the current length', () => {
  assert.deepEqual(lengthChoices({ startMinute: null, minutes: null }), [15, 30, 45, 60, 90, 120])
  assert.deepEqual(lengthChoices({ startMinute: 8 * 60, minutes: 50 }), [15, 30, 45, 50, 60, 90, 120])
  assert.deepEqual(lengthChoices({ startMinute: 23 * 60 + 30, minutes: 30 }), [15, 30])
})

test('a start time does not reorder a view: the learner\'s drag order stands', () => {
  const tasks = [
    task('untimed', { dueDate: TODAY }),
    task('early', { dueDate: TODAY, startMinute: 8 * 60 }),
    task('late', { dueDate: TODAY, startMinute: 20 * 60 })
  ]
  assert.deepEqual(shape(buildGroups(tasks, 'today', TODAY)), [['today', ['untimed', 'early', 'late']]])
  assert.deepEqual(buildGroups(tasks, 'week', TODAY)[0].rows.map((row) => row.task.title), ['untimed', 'early', 'late'])
})
