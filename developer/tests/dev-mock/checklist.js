// The `checklist` command for the browser preview: same actions and snapshot as
// crates/ielts-db/src/checklist, kept in memory. Automatic check-ins are not simulated.
import { addDays, localDayOf, nextDate } from '../../../apps/writing-vue/src/modules/checklist/checklistCore.js'

const LISTS = [['inbox', '收集箱', 'stone'], ['reading', '阅读', 'cobalt'], ['listening', '听力', 'grass'],
  ['writing', '写作', 'vermilion'], ['speaking', '口语', 'pink'], ['vocabulary', '词汇', 'mustard']]
const CLOSED_DAYS = 7
const BLANK = { listId: 'inbox', parentId: null, title: '', note: '', dueDate: null, startMinute: null, repeat: null, repeatUntil: null, priority: 0, pinned: false,
  minutes: null, origin: 'user', skill: '', why: '', status: 'open', closedAt: null, autoCheck: false, automatic: false,
  receipt: null, focusSeconds: 0 }

const today = () => localDayOf(Date.now())
/** No day, no time; a timed task belongs to a day and ends by midnight. */
function settleTime(task, fail) {
  if (!task.dueDate) task.startMinute = null
  if (task.startMinute !== null && task.startMinute + (task.minutes || 1) > 1440) throw fail('invalid_schedule', '任务不能跨过午夜')
  return task
}
const clone = (value) => JSON.parse(JSON.stringify(value))

function seed(id) {
  const day = today()
  const ago = (hours) => new Date(Date.now() - hours * 3600000).toISOString()
  const parent = id()
  return [
    { title: '判断题', listId: 'reading', dueDate: day, minutes: 15, origin: 'rule', skill: 'reading.tfng', why: '已有 6 条练习证据，检查这项技能能否稳定发挥。', autoCheck: true },
    { title: 'Task 2 论证展开', listId: 'writing', dueDate: day, startMinute: 840, minutes: 40, priority: 3, origin: 'nina', why: '上次的第二段缺少例子。', autoCheck: true, pinned: true },
    { id: parent, title: '整理 Section 3 的笔记缩写', listId: 'listening', dueDate: day, priority: 2, note: '先听一遍，再对照原文。' },
    { title: '常用连接词', listId: 'listening', parentId: parent },
    { title: '数字与单位', listId: 'listening', parentId: parent, status: 'done', closedAt: ago(1) },
    { title: '听写 40 个单词', listId: 'vocabulary', dueDate: addDays(day, -2), startMinute: 450, repeat: '1234567', minutes: 10, autoCheck: true },
    { title: 'Part 2：描述一次旅行', listId: 'speaking', dueDate: addDays(day, 1) },
    { title: '预约考试', dueDate: addDays(day, 4) },
    { title: '剑 18 Test 2 Passage 1', listId: 'reading', dueDate: day, status: 'done', closedAt: ago(0.2), automatic: true,
      receipt: { correct: 11, total: 13, band: null, attemptId: 'mock', assetId: 'mock' } }
  ].map((task, index) => ({ ...BLANK, id: id(), createdAt: ago(48 - index), position: index + 1, ...task }))
}

/** `fail(code, message)` builds the rejection the real command would send; `history()` lists the practice records. */
export function createChecklist(fail, history = () => []) {
  let count = 0
  const id = () => `task-${++count}`
  const last = () => Math.max(0, ...tasks.map((task) => task.position)) + 1
  const lists = LISTS.map(([key, name, color]) => ({ id: key, name, color, builtin: true }))
  let tasks = seed(id)
  const find = (key) => {
    const task = tasks.find((row) => row.id === key)
    if (!task) throw fail('command_rejected', '任务不存在')
    return task
  }
  const view = (task) => {
    const owner = task.parentId ? find(task.parentId) : task
    return { ...task, occurrence: owner.repeat ? owner.id + '@' + owner.dueDate : null }
  }
  const advance = (task, next, skipped) => {
    const children = tasks.filter((child) => child.parentId === task.id && child.status !== 'abandoned')
    const closedAt = new Date().toISOString()
    const status = skipped ? 'abandoned' : 'done'
    const parentId = id()
    if (!skipped || task.focusSeconds || children.some((child) => child.focusSeconds)) {
      tasks.push({ ...task, id: parentId, repeat: null, repeatUntil: null, status, closedAt })
    }
    for (const child of children) {
      if (child.focusSeconds) tasks.push({ ...child, id: id(), parentId, status: child.status === 'done' ? 'done' : status, closedAt })
      Object.assign(child, { status: 'open', closedAt: null, focusSeconds: 0 })
    }
    Object.assign(task, { dueDate: next, focusSeconds: 0 })
  }
  const close = (key, status) => {
    const task = find(key)
    if (task.status !== 'open') return
    const closedAt = new Date().toISOString()
    const next = nextDate(task, today())
    if (next && status === 'done') return advance(task, next, false)
    for (const row of [task, ...tasks.filter((child) => child.parentId === key && child.status === 'open')]) Object.assign(row, { status, closedAt })
  }
  const actions = {
    read: () => ({}),
    add: ({ task }) => {
      const listId = task.parentId ? find(task.parentId).listId : task.listId || 'inbox'
      const day = task.dueDate || (task.startMinute != null || task.repeat ? today() : null)
      const row = settleTime({ ...BLANK, ...task, dueDate: day, listId, id: id(), createdAt: new Date().toISOString(), position: last() }, fail)
      tasks.push(row)
      return { createdId: row.id }
    },
    update: ({ id: key, patch }) => {
      const task = find(key)
      settleTime({ ...task, ...patch }, fail)
      if (patch.startMinute != null && !task.dueDate && !patch.dueDate) task.dueDate = today()
      if (patch.listId && patch.listId !== task.listId) task.parentId = null
      if (patch.repeat && !task.dueDate) task.dueDate = today()
      if (patch.dueDate === null || patch.repeat === null) Object.assign(task, { repeat: null, repeatUntil: null })
      Object.assign(task, patch, patch.parentId ? { listId: find(patch.parentId).listId, repeat: null, repeatUntil: null } : {})
      settleTime(task, fail)
      for (const child of tasks) if (child.parentId === key) child.listId = task.listId
    },
    move: ({ id: key, patch, anchor }) => {
      actions.update({ id: key, patch })
      if (!anchor) return
      const target = find(anchor.id).position + Number(anchor.after)
      for (const task of tasks) if (task.position >= target) task.position += 1
      find(key).position = target
    },
    complete: ({ id: key }) => close(key, 'done'),
    abandon: ({ id: key }) => close(key, 'abandoned'),
    reopen: ({ id: key }) => { Object.assign(find(key), { status: 'open', closedAt: null, automatic: false, receipt: null }) },
    skipCycle: ({ id: key }) => {
      const task = find(key)
      const next = nextDate(task, today())
      if (!next) throw fail('command_rejected', '没有下一期')
      advance(task, next, true)
    },
    postponeOverdue: () => { for (const task of tasks) if (task.status === 'open' && task.dueDate && task.dueDate < today()) task.dueDate = today() },
    remove: ({ id: key }) => { tasks = tasks.filter((task) => task.id !== key && task.parentId !== key) },
    launch: ({ id: key }) => { find(key).autoCheck = true; return { assetId: null } },
    focus: ({ id: key, seconds }) => { find(key).focusSeconds += seconds },
    addList: ({ name, color }) => { const key = `list-${++count}`; lists.push({ id: key, name, color, builtin: false }); return { createdId: key } },
    updateList: ({ id: key, name, color }) => { Object.assign(lists.find((list) => list.id === key), { name, color }) },
    removeList: ({ id: key }) => {
      lists.splice(lists.findIndex((list) => list.id === key), 1)
      for (const task of tasks) if (task.listId === key) task.listId = 'inbox'
    }
  }

  function run({ action }) {
    if (action.kind === 'range') {
      const { from, to } = action
      if (to < from || addDays(from, 41) < to) throw fail('invalid_schedule', '日期范围不正确')
      const inside = (day) => day >= from && day <= to
      const sessions = history().filter((item) => item.submittedAt && inside(localDayOf(item.submittedAt))).map((record) => {
        const end = new Date(record.submittedAt)
        const spent = record.durationMs || 0
        return { start: spent > 0 && spent <= 4 * 3600000 ? new Date(end - spent).toISOString() : null, end: end.toISOString(), record }
      })
      return clone({ from, to, sessions, tasks: tasks.filter((task) => {
        const day = task.dueDate || (task.closedAt && localDayOf(task.closedAt))
        return day && (inside(day) || (task.repeat && task.status === 'open' && day <= to))
      }).map(view) })
    }
    if (['complete', 'skipCycle', 'focus'].includes(action.kind)) {
      const task = find(action.id)
      if (task.status !== 'open' || view(task).occurrence !== (action.occurrence ?? null)) {
        throw fail('checklist.stale_occurrence', '任务已变化，请刷新后重试')
      }
    }
    const extra = actions[action.kind](action)
    const since = addDays(today(), 1 - CLOSED_DAYS)
    return clone({ today: today(), lists, tasks: tasks.filter((task) => !task.closedAt || localDayOf(task.closedAt) >= since).map(view), ...extra })
  }
  const matches = (task, fields) => Object.entries(fields).every(([key, value]) => task[key] === value)
  /** Nina's edit_schedule: one new task tomorrow and one open task of today moved two hours later. */
  function planForNina() {
    const day = addDays(today(), 1)
    const added = { title: '做一篇判断题为主的阅读', listId: 'reading', dueDate: day, startMinute: 600, minutes: 60 }
    const id = actions.add({ task: { ...added, origin: 'nina', autoCheck: true } }).createdId
    const edits = [{ taskId: id, kind: 'added', title: added.title, before: {}, after: { ...added, status: 'open' } }]
    const moved = tasks.find((task) => task.status === 'open' && task.dueDate === today() && task.startMinute != null && task.startMinute < 1200)
    if (moved) {
      const to = moved.startMinute + 120
      edits.push({ taskId: moved.id, kind: 'changed', title: moved.title, before: { dueDate: moved.dueDate, startMinute: moved.startMinute }, after: { dueDate: moved.dueDate, startMinute: to } })
      actions.update({ id: moved.id, patch: { startMinute: to } })
    }
    return clone(edits)
  }
  /** Newest first; a task the learner changed since stays as it is. */
  function undoForNina(edits) {
    const outcomes = edits.map(() => 'skipped')
    edits.forEach((edit, index) => {
      const task = tasks.find((row) => row.id === edit.taskId)
      if (!task || !matches(task, edit.after)) return
      if (edit.kind === 'added') tasks = tasks.filter((row) => row.id !== edit.taskId)
      else Object.assign(task, edit.before)
      outcomes[index] = 'undone'
    })
    return outcomes
  }
  return { run, planForNina, undoForNina: (edits) => undoForNina([...edits].reverse()).reverse() }
}
