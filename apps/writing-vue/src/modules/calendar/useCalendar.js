import { computed, reactive, ref, shallowRef, watch } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import { checklistAction } from '@/api/checklist-repository.js'
import { normalizeHistoryViewModel } from '@/api/history-view-model.js'
import { onlineReadingSuite } from '@/api/online-reading-suite.js'
import { t, formatUiError } from '@/i18n/index.js'
import { toRecord } from '@/modules/history/records.js'
import { useChecklist } from '@/modules/checklist/useChecklist.js'
import { useDayMoods } from '@/modules/day-mood/useDayMoods.js'
import { VIEWS, daysIn, isDay, rangeOf, sessionItems, taskItems } from './calendarCore.js'

const KEYS = ['calendar', 'date', 'task']
const LONGEST_MS = 4 * 3600000

/** The calendar replaces the page it is opened from; the address says so. */
export function useCalendarRoute() {
  const route = useRoute()
  const router = useRouter()
  const without = () => Object.fromEntries(Object.entries(route.query).filter(([key]) => !KEYS.includes(key)))
  const view = computed(() => (VIEWS.includes(route.query.calendar) ? route.query.calendar : ''))

  const open = (wanted, date) => router.push({ query: { ...without(), calendar: wanted, ...(date ? { date } : {}) } }).catch(() => {})
  const show = (changes) => router.replace({ query: { ...route.query, task: undefined, ...changes } }).catch(() => {})
  function close() {
    const target = router.resolve({ query: without() }).fullPath
    if (window.history.state?.back === target) router.back()
    else router.replace(target).catch(() => {})
  }
  return reactive({ view, open, show, close })
}

/** Which layers are drawn; kept while the app runs. */
const layers = reactive({ tasks: true, practice: true })

function sessionView({ start, end, record, words }) {
  if (words) {
    return {
      id: `words-${end}`, start, end, tone: 'vocabulary', route: { name: 'Vocabulary' },
      title: t(words.mode === 'dictation' ? 'calendar.dictation' : 'calendar.word-review', { count: words.count }),
      score: `${words.correct}/${words.count}`
    }
  }
  const row = toRecord(normalizeHistoryViewModel(record))
  const score = row.score.display
  return {
    id: row.id, start, end, tone: row.activity, route: row.detailRoute, title: row.title,
    savedRecord: row.savedDetail ? row : null,
    score: score && score !== '—' ? score : row.status === 'completed' ? '' : row.subtitle
  }
}

function onlineView(suite) {
  const span = Date.parse(suite.completedAt) - Date.parse(suite.createdAt)
  return {
    id: suite.id, end: suite.completedAt, start: span > 0 && span <= LONGEST_MS ? suite.createdAt : null,
    tone: 'reading', route: { name: 'OnlineReadingSuite', params: { suiteId: suite.id } },
    title: suite.titles.filter(Boolean).join(' / ') || t('history.full-reading-set'),
    score: suite.total > 0 ? `${suite.correct}/${suite.total}` : ''
  }
}

/** What the open calendar shows: the days, tasks and practice of one page. */
export function useCalendar() {
  const route = useRoute()
  const nav = useCalendarRoute()
  const store = useChecklist({ live: true })
  const online = shallowRef([])
  const data = shallowRef({ from: '', to: '', tasks: [], sessions: [] })
  const error = ref('')
  const gone = shallowRef(new Set())

  const view = computed(() => nav.view || 'week')
  const date = computed(() => (isDay(route.query.date) ? route.query.date : store.today))
  const range = computed(() => rangeOf(view.value, date.value))
  const days = computed(() => daysIn(range.value))

  let latest = 0
  async function load() {
    const { from, to } = range.value
    const mine = ++latest
    try {
      const result = await checklistAction({ kind: 'range', from, to })
      if (mine !== latest) return
      data.value = result
      // Deleted tasks have left the stored page for good.
      const stored = new Set(result.tasks.map((task) => task.id))
      gone.value = new Set([...gone.value].filter((id) => stored.has(id)))
      error.value = ''
    } catch (failure) {
      if (mine === latest) error.value = formatUiError(failure, 'calendar.failed')
    }
  }
  // Every change to the checklist may move something on the calendar.
  watch([() => `${range.value.from} ${range.value.to}`, () => store.tasks], load, { immediate: true })
  watch(range, ({ from, to }) => { void useDayMoods().load(from, to) }, { immediate: true })
  // A deleted task stays hidden until the stored page has caught up; an undo brings it back.
  watch(() => store.removal, (now, before) => {
    if (now) gone.value = new Set([...gone.value, now.id])
    else if (before && store.findTask(before.id)) gone.value = new Set([...gone.value].filter((id) => id !== before.id))
  })
  onlineReadingSuite.list().then((suites) => { online.value = suites || [] }).catch(() => {})

  /** The stored page, overlaid with what the shared checklist already knows. */
  const tasks = computed(() => {
    const live = new Map(store.tasks.map((task) => [task.id, task]))
    const rows = data.value.tasks.filter((task) => !gone.value.has(task.id) && !gone.value.has(task.parentId))
    const known = new Set(rows.map((task) => task.id))
    return [...rows.map((task) => live.get(task.id) || task), ...store.tasks.filter((task) => !known.has(task.id) && task.dueDate && !gone.value.has(task.id))]
  })
  const sessions = computed(() => [
    ...data.value.sessions.map(sessionView),
    ...online.value.filter((suite) => suite.status === 'completed' && suite.completedAt).map(onlineView)
  ])
  const items = computed(() => [
    ...(layers.tasks ? taskItems(tasks.value, range.value, store.today) : []),
    ...(layers.practice ? sessionItems(sessions.value, range.value) : [])
  ])
  const unscheduled = computed(() => store.tasks
    .filter((task) => task.status === 'open' && !task.dueDate && !task.parentId)
    .sort((a, b) => a.position - b.position))
  const task = computed(() => {
    const id = String(route.query.task || '')
    return store.findTask(id) || tasks.value.find((row) => row.id === id) || null
  })

  return reactive({ nav, store, layers, view, date, range, days, items, unscheduled, task, error, load })
}
