import assert from 'node:assert/strict'
import { test } from 'node:test'
import {
  addDays, buildGroups, countOpen, dayProgress, daysBetween, draftFor, monthGrid, parentCandidates, shiftMonth, subtasksOf
} from '../../../apps/writing-vue/src/modules/checklist/checklistCore.js'

const TODAY = '2026-12-13'
let count = 0
const task = (title, fields = {}) => ({
  id: title, title, listId: 'inbox', parentId: null, dueDate: null, priority: 0, pinned: false, minutes: null,
  status: 'open', closedAt: null, createdAt: `2026-12-01T00:00:${String(count++).padStart(2, '0')}Z`, ...fields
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
    ['overdue', ['late']], ['today', ['pinned', 'urgent', 'plain']], ['closed', ['done now']]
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
  assert.deepEqual(subtasksOf(tasks, 'parent').map((row) => row.id), ['early', 'undated'])
})

test('a parent may be any open top-level task, and a task with subtasks stays on top', () => {
  const tasks = [task('a'), task('b'), task('child', { parentId: 'a' }), task('closed', { status: 'done', closedAt: '2026-12-13T00:00:00Z' })]
  assert.deepEqual(parentCandidates(tasks, tasks[1]).map((row) => row.id), ['a'])
  assert.deepEqual(parentCandidates(tasks, tasks[2]).map((row) => row.id), ['b'])
  assert.deepEqual(parentCandidates(tasks, tasks[0]), [])
  assert.deepEqual(parentCandidates(tasks, tasks[1], 'zzz'), [])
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
