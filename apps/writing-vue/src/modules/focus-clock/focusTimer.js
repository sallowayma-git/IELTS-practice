// Pure timer rules. Time is kept as timestamps, so a throttled or hidden window
// never drifts. No Vue or Tauri imports so node:test can load it.

export const FOCUS_MINUTES = Object.freeze([15, 25, 45, 60])
export const BREAK_MINUTES = 5
/** A longer silence than this means the computer slept; that time is not focus. */
export const SLEEP_GAP_MS = 5 * 60000

/** `minutes` is null for a stopwatch. `phase`: 'focus' | 'break'. */
export function startTimer(now, minutes = null, phase = 'focus') {
  return { phase, limitMs: minutes === null ? null : minutes * 60000, savedMs: 0, startedAt: now, seenAt: now }
}

export function elapsedMs(timer, now) {
  const total = timer.savedMs + (timer.startedAt === null ? 0 : Math.max(0, now - timer.startedAt))
  return timer.limitMs === null ? total : Math.min(total, timer.limitMs)
}

export const isRunning = (timer) => timer.startedAt !== null
export const isOver = (timer, now) => timer.limitMs !== null && elapsedMs(timer, now) >= timer.limitMs

export function pauseTimer(timer, now) {
  return { ...timer, savedMs: elapsedMs(timer, now), startedAt: null }
}

export function resumeTimer(timer, now) {
  return isRunning(timer) ? timer : { ...timer, startedAt: now, seenAt: now }
}

/** Note that the timer was alive at `now`. After a sleep it stops where it was last seen. */
export function touchTimer(timer, now) {
  if (!isRunning(timer)) return timer
  if (now - timer.seenAt > SLEEP_GAP_MS) return pauseTimer(timer, timer.seenAt)
  return { ...timer, seenAt: now }
}

/** Seconds on the face: counted up, or left to go. */
export function shownSeconds(timer, now) {
  const elapsed = elapsedMs(timer, now)
  return timer.limitMs === null ? Math.floor(elapsed / 1000) : Math.ceil((timer.limitMs - elapsed) / 1000)
}

/** `h:mm:ss`, without the hours while there are none. */
export function timerDigits(seconds) {
  const parts = [Math.floor(seconds / 3600), Math.floor(seconds / 60) % 60, seconds % 60]
  return (parts[0] ? parts : parts.slice(1)).map((value) => String(value).padStart(2, '0'))
}
