import { onBeforeUnmount, onMounted, reactive, ref, shallowRef } from 'vue'
import { listen } from '@tauri-apps/api/event'
import { getDayMoods, setDayMood } from '@/api/day-mood-repository.js'
import { isTauriRuntime } from '@/api/tauri-bridge.js'
import { formatUiError } from '@/i18n/index.js'
import { localDayOf } from '@/modules/checklist/checklistCore.js'

// One monster per day for the whole app. The host decides which; overview,
// notebook and calendar only read this.

const moods = shallowRef({})
const today = ref(localDayOf(Date.now()))
/** The open picker: `{ day, x, y, returnFocus }`. */
const picker = shallowRef(null)
const error = ref('')
let shown = null
let queue = Promise.resolve()

/** Calls are queued, so a slow read never covers a newer pick. */
function run(call, from, to) {
  const sent = queue.then(async () => {
    const answer = await call()
    // A day without an answer in the range no longer has a monster.
    const kept = Object.entries(moods.value).filter(([day]) => day < from || day > to)
    moods.value = { ...Object.fromEntries(kept), ...answer.moods }
    today.value = answer.today
  })
  queue = sent.catch(() => {})
  return sent
}

/** Read the days of a page; a failed read keeps what is shown. */
function load(from, to) {
  shown = { from, to }
  return run(() => getDayMoods(from, to), from, to).catch(() => {})
}

function refresh() {
  const now = localDayOf(Date.now())
  const { from, to } = shown || { from: now, to: now }
  return load(from, to)
}

function openPicker(event, day) {
  const box = event.currentTarget.getBoundingClientRect()
  // The context-menu key reports no pointer position.
  const pointer = event.clientX || event.clientY
  error.value = ''
  picker.value = {
    day, returnFocus: document.activeElement,
    x: pointer ? event.clientX : box.left, y: pointer ? event.clientY : box.bottom
  }
}

function closePicker() {
  const target = picker.value?.returnFocus
  picker.value = null
  if (target?.isConnected) target.focus({ preventScroll: true })
}

async function pick(mood) {
  const { day } = picker.value
  try {
    await run(() => setDayMood(day, mood), day, day)
    if (picker.value?.day === day) closePicker()
  } catch (failure) {
    error.value = formatUiError(failure, 'mood.failed')
  }
}

const store = reactive({ moods, today, picker, error, load, openPicker, closePicker, pick })

export const useDayMoods = () => store

/** Mounted once: today's monster at start, then after midnight, new notes and returning to the app. */
export function keepDayMoodsFresh() {
  let timer
  let stop
  let gone = false
  onMounted(async () => {
    void refresh()
    timer = setInterval(() => { if (localDayOf(Date.now()) !== today.value || !moods.value[today.value]) void refresh() }, 30000)
    window.addEventListener('focus', refresh)
    if (!isTauriRuntime()) return
    stop = await listen('daily-journal-updated', refresh).catch(() => null)
    if (gone) stop?.()
  })
  onBeforeUnmount(() => {
    gone = true
    stop?.()
    clearInterval(timer)
    window.removeEventListener('focus', refresh)
  })
}
