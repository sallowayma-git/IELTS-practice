import { computed, onBeforeUnmount, onMounted, reactive, readonly, ref, shallowRef } from 'vue'
import { checklistAction } from '@/api/checklist-repository.js'
import { t, formatUiError } from '@/i18n/index.js'
import { weeklyTarget } from '@/modules/notebook/weekly.js'
import { localDayOf } from './checklistCore.js'
import { lanHides, lanRefusalMessage } from '@/utils/lan-mode.js'
import { useDeviceSyncRefresh } from '@/composables/useDeviceSyncRefresh.js'

// One checklist for the whole app: the page, the overview card and Nina's cards
// read this state, and every change goes through run().

const UNDO_MS = 5000
const snapshot = shallowRef({ today: localDayOf(Date.now()), lists: [], tasks: [] })
const loaded = ref(false)
const error = ref('')
/** The task waiting out its undo window: hidden everywhere, not yet deleted. */
const removal = ref(null)
/** Right-click menu: the task, where it opens, and what to focus afterwards. */
const menu = shallowRef(null)
let removalTimer
/** Changes sent and not yet answered; a background reload waits for them. */
const working = ref(0)
const transitioning = reactive(new Set())
let queue = Promise.resolve()

const lists = computed(() => snapshot.value.lists)
const today = computed(() => snapshot.value.today)
const tasks = computed(() => {
  const hidden = removal.value?.id
  return hidden ? snapshot.value.tasks.filter((task) => task.id !== hidden && task.parentId !== hidden) : snapshot.value.tasks
})

function accept(result) {
  snapshot.value = { today: result.today, lists: result.lists, tasks: result.tasks }
  loaded.value = true
}

/** Send one action. Calls are queued, so a later snapshot never loses to an earlier one. */
function run(action) {
  const reading = action.kind === 'read'
  if (!reading) working.value++
  const sent = queue.then(async () => {
    try {
      const result = await checklistAction(action)
      accept(result)
      error.value = ''
      return result
    } catch (failure) {
      if (failure?.code === 'checklist.stale_occurrence') {
        // Refresh inside this queue slot. Never replay a click against the new date.
        const current = await checklistAction({ kind: 'read' }).catch(() => null)
        if (current) accept(current)
        error.value = t('checklist.stale-occurrence')
      } else {
        error.value = formatUiError(failure, 'checklist.failed')
      }
      return null
    } finally {
      if (!reading) working.value--
    }
  })
  queue = sent
  return sent
}

const load = () => run({ kind: 'read' })
const add = (task) => run({ kind: 'add', task })
const update = (id, patch) => run({ kind: 'update', id, patch })
const pending = (task) => transitioning.has(task.id) || Boolean(task.parentId && transitioning.has(task.parentId))

/** Lock immediately, before this change even reaches the head of the IPC queue.
 * A repeat keeps its id, so send the occurrence the learner actually saw. */
async function act(kind, id, task = findTask(id)) {
  if (!['complete', 'reopen', 'skipCycle', 'abandon'].includes(kind)) return run({ kind, id })
  if (pending(task || { id })) return null
  transitioning.add(id)
  try {
    const action = { kind, id }
    if (kind === 'complete' || kind === 'skipCycle') action.occurrence = task?.occurrence ?? null
    return await run(action)
  } finally {
    transitioning.delete(id)
  }
}

/** The box: close an open task, reopen a closed one. */
function toggle(task) {
  return act(task.status === 'open' ? 'complete' : 'reopen', task.id, task)
}

async function commitRemoval() {
  clearTimeout(removalTimer)
  const task = removal.value
  if (!task) return
  await act('remove', task.id)
  if (removal.value?.id === task.id) removal.value = null
}

/** Hide now, delete after the undo window. A second delete settles the first. */
async function remove(task) {
  await commitRemoval()
  removal.value = task
  removalTimer = setTimeout(commitRemoval, UNDO_MS)
}

function undoRemove() {
  clearTimeout(removalTimer)
  removal.value = null
}

/** Where practising a task happens. Starting it also binds the next submission to it. */
async function practiceRoute(task) {
  if (task.listId === 'speaking') {
    if (lanHides('idictation')) {
      error.value = lanRefusalMessage()
      return null
    }
    return { name: 'IdictationSpeaking' }
  }
  const result = await act('launch', task.id)
  if (!result) return null
  if (task.listId === 'writing') return { name: 'Compose' }
  if (task.listId === 'vocabulary') return { name: 'Vocabulary', query: { mode: 'dictation' } }
  if (result.assetId) {
    return { name: task.listId === 'reading' ? 'PracticeReading' : 'PracticeListening', params: { assetId: result.assetId } }
  }
  if (task.listId === 'listening') return { name: 'ListeningLibrary' }
  return (task.skill && weeklyTarget({ type: 'kind', key: task.skill })) || { path: '/', query: { view: 'browse' } }
}

function openMenu(event, task) {
  if (pending(task)) return
  const box = event.currentTarget.getBoundingClientRect()
  // The context-menu key reports no pointer position.
  const pointer = event.type === 'contextmenu' && (event.clientX || event.clientY)
  menu.value = {
    task,
    x: pointer ? event.clientX : box.left + Math.min(box.width, 24),
    y: pointer ? event.clientY : box.bottom,
    returnFocus: document.activeElement
  }
}

function closeMenu() {
  const target = menu.value?.returnFocus
  menu.value = null
  if (target?.isConnected) target.focus({ preventScroll: true })
}

const findTask = (id) => tasks.value.find((task) => task.id === id) || null
const findList = (id) => lists.value.find((list) => list.id === id) || null

/** Built-in lists follow the interface language; the learner's own keep their name. */
function listName(id) {
  const list = findList(id)
  if (!list) return ''
  return list.builtin ? t(`checklist.list-${list.id}`) : list.name
}

const store = reactive({
  lists, tasks, today,
  loaded: readonly(loaded), error: readonly(error), removal: readonly(removal), menu,
  load, add, update, act, run, pending, toggle, remove, undoRemove, commitRemoval, practiceRoute,
  openMenu, closeMenu, findTask, findList, listName
})

/** A change in flight, an undo window, a menu or dialog, or a field being typed in. */
function learnerIsBusy() {
  const field = document.activeElement
  const typing = Boolean(field?.matches?.('input:not([type=checkbox]):not([type=radio]), textarea, select, [contenteditable]'))
  return Boolean(working.value || removal.value || menu.value || typing || document.querySelector('dialog[open]'))
}

/** Shared state. `live` keeps it fresh while the caller is mounted. */
export function useChecklist({ live = false } = {}) {
  if (live) {
    useDeviceSyncRefresh(() => load(), { busy: learnerIsBusy })
    let timer
    const refresh = () => { void load() }
    const onDayChange = () => { if (localDayOf(Date.now()) !== today.value) refresh() }
    onMounted(() => {
      refresh()
      timer = setInterval(onDayChange, 30000)
      window.addEventListener('focus', refresh)
    })
    onBeforeUnmount(() => {
      clearInterval(timer)
      window.removeEventListener('focus', refresh)
    })
  }
  return store
}
