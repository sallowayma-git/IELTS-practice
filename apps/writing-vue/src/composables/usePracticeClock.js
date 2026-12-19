import { computed, onBeforeUnmount, onMounted, ref, shallowRef } from 'vue'
import { practiceDay } from '../utils/practice-day.js'

const now = shallowRef(new Date())
const today = computed(() => practiceDay(now.value))
const resumed = ref(0)
let users = 0
let timer

// Align with the next minute, including local midnight. A sleeping webview
// catches up immediately on visibility, focus or a restored page.
function tick() {
  clearTimeout(timer)
  now.value = new Date()
  if (!document.hidden) timer = setTimeout(tick, 60_000 - now.value.getTime() % 60_000)
}

function resume() {
  if (document.hidden) {
    clearTimeout(timer)
    return
  }
  tick()
  resumed.value++
}

/** One timer for every mounted practice surface. Only reload data on a
 * date change or resume, never for each relative-time update. */
export function usePracticeClock() {
  if (!users) now.value = new Date()
  onMounted(() => {
    if (++users !== 1) return
    tick()
    window.addEventListener('focus', resume)
    window.addEventListener('pageshow', resume)
    document.addEventListener('visibilitychange', resume)
  })
  onBeforeUnmount(() => {
    if (--users) return
    clearTimeout(timer)
    window.removeEventListener('focus', resume)
    window.removeEventListener('pageshow', resume)
    document.removeEventListener('visibilitychange', resume)
  })
  return { now, today, resumed }
}
