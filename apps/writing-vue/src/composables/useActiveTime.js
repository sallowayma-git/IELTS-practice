import { onBeforeUnmount, onMounted } from 'vue'

/** Without a key or pointer for this long, the learner has stepped away. */
const IDLE_MS = 5 * 60_000
const ACTIVITY = ['keydown', 'pointerdown', 'pointermove', 'wheel']

/** Time spent on a page: the gaps between signs of activity, but not long ones. */
export function createActiveTime(now = Date.now) {
  let total = 0
  let last = null

  function read() {
    if (last === null) return total
    const gap = now() - last
    return total + (gap > IDLE_MS ? 0 : Math.max(0, gap))
  }

  function touch() {
    total = read()
    last = now()
  }

  return {
    read,
    touch,
    pause() {
      total = read()
      last = null
    },
    /** Start from `ms`, the time already spent on an earlier visit. */
    reset(ms = 0) {
      total = Number(ms) || 0
      if (last !== null) last = now()
    }
  }
}

export function useActiveTime() {
  const clock = createActiveTime()
  const onVisibility = () => (document.hidden ? clock.pause() : clock.touch())
  onMounted(() => {
    clock.touch()
    for (const name of ACTIVITY) window.addEventListener(name, clock.touch, { passive: true })
    document.addEventListener('visibilitychange', onVisibility)
  })
  onBeforeUnmount(() => {
    for (const name of ACTIVITY) window.removeEventListener(name, clock.touch)
    document.removeEventListener('visibilitychange', onVisibility)
  })
  return clock
}
