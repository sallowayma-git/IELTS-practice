// The `checklist` command for the browser preview: same actions and snapshot as
// crates/ielts-db/src/checklist, kept in memory. Automatic check-ins are not simulated.
import { addDays, localDayOf } from '../../../apps/writing-vue/src/modules/checklist/checklistCore.js'

const LISTS = [['inbox', '收集箱', 'stone'], ['reading', '阅读', 'cobalt'], ['listening', '听力', 'grass'],
  ['writing', '写作', 'vermilion'], ['speaking', '口语', 'pink'], ['vocabulary', '词汇', 'mustard']]
const CLOSED_DAYS = 7
const BLANK = { listId: 'inbox', parentId: null, title: '', note: '', dueDate: null, repeat: null, priority: 0, pinned: false,
  minutes: null, origin: 'user', skill: '', why: '', status: 'open', closedAt: null, autoCheck: false, automatic: false,
  receipt: null, focusSeconds: 0 }

const today = () => localDayOf(Date.now())
const clone = (value) => JSON.parse(JSON.stringify(value))

function nextDate(rule, from) {
  const weekday = (day) => new Date(`${day}T00:00:00Z`).getUTCDay()
  let next = from
  do next = addDays(next, rule === 'weekly' ? 7 : 1)
  while (next <= today() || (rule === 'weekdays' && [0, 6].includes(weekday(next))))
  return next
}

function seed(id) {
  const day = today()
  const ago = (hours) => new Date(Date.now() - hours * 3600000).toISOString()
  const parent = id()
  return [
    { title: '判断题', listId: 'reading', dueDate: day, minutes: 15, origin: 'rule', skill: 'reading.tfng', why: '已有 6 条练习证据，检查这项技能能否稳定发挥。', autoCheck: true },
    { title: 'Task 2 论证展开', listId: 'writing', dueDate: day, minutes: 40, priority: 3, origin: 'nina', why: '上次的第二段缺少例子。', autoCheck: true, pinned: true },
    { id: parent, title: '整理 Section 3 的笔记缩写', listId: 'listening', dueDate: day, priority: 2, note: '先听一遍，再对照原文。' },
    { title: '常用连接词', listId: 'listening', parentId: parent },
    { title: '数字与单位', listId: 'listening', parentId: parent, status: 'done', closedAt: ago(1) },
    { title: '听写 40 个单词', listId: 'vocabulary', dueDate: addDays(day, -2), repeat: 'daily', minutes: 10, autoCheck: true },
    { title: 'Part 2：描述一次旅行', listId: 'speaking', dueDate: addDays(day, 1) },
    { title: '预约考试', dueDate: addDays(day, 4) },
    { title: '剑 18 Test 2 Passage 1', listId: 'reading', dueDate: day, status: 'done', closedAt: ago(0.2), automatic: true,
      receipt: { correct: 11, total: 13, band: null, attemptId: 'mock', assetId: 'mock' } }
  ].map((task, index) => ({ ...BLANK, id: id(), createdAt: ago(48 - index), position: index + 1, ...task }))
}

/** `fail(code, message)` builds the rejection the real command would send. */
export function createChecklist(fail) {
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
  const close = (key, status) => {
    const task = find(key)
    if (task.status !== 'open') return
    const closedAt = new Date().toISOString()
    if (task.repeat && status === 'done') {
      tasks.push({ ...task, id: id(), repeat: null, status, closedAt })
      task.dueDate = nextDate(task.repeat, task.dueDate)
      return
    }
    for (const row of [task, ...tasks.filter((child) => child.parentId === key && child.status === 'open')]) Object.assign(row, { status, closedAt })
  }
  const actions = {
    read: () => ({}),
    add: ({ task }) => {
      const listId = task.parentId ? find(task.parentId).listId : task.listId || 'inbox'
      const row = { ...BLANK, ...task, listId, id: id(), createdAt: new Date().toISOString(), position: last() }
      tasks.push(row)
      return { createdId: row.id }
    },
    update: ({ id: key, patch }) => {
      const task = find(key)
      if (patch.listId && patch.listId !== task.listId) task.parentId = null
      if (patch.repeat && !task.dueDate) task.dueDate = today()
      if (patch.dueDate === null) task.repeat = null
      Object.assign(task, patch, patch.parentId ? { listId: find(patch.parentId).listId, repeat: null } : {})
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
    skipCycle: ({ id: key }) => { const task = find(key); task.dueDate = nextDate(task.repeat, task.dueDate) },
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
    if (action.kind === 'day') {
      return clone({ day: action.day, lists, tasks: tasks.filter((task) => !task.parentId
        && (task.closedAt ? localDayOf(task.closedAt) === action.day : task.dueDate === action.day)) })
    }
    const extra = actions[action.kind](action)
    const since = addDays(today(), 1 - CLOSED_DAYS)
    return clone({ today: today(), lists, tasks: tasks.filter((task) => !task.closedAt || localDayOf(task.closedAt) >= since), ...extra })
  }
  /** Nina's tool writes through the same store. */
  return { run, addForNina: (rows, inDays) => rows.map((task) => actions.add({ task: { ...task, dueDate: addDays(today(), inDays), origin: 'nina' } }).createdId) }
}
