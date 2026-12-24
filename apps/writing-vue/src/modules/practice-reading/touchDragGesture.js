// What one finger or pen press on a drag option means. No DOM, no timers: the
// caller passes event positions and timestamps.

export const HOLD_MS = 150
const SIDEWAYS_PX = 8
/** A quick swipe this far up or down belongs to the pane, not the option. */
const SWIPE_PX = 8
/** A finger this still is holding, and moving further afterwards picks up. */
const STILL_PX = 5
/** Never getting further than this is a tap, even if a drag had begun. */
const TAP_PX = 10

export function createPressGesture(pointerId, x, y, at) {
  let dragging = false
  let drifted = false
  let over = false
  let farthest = 0

  const held = (now) => !drifted && now - at >= HOLD_MS

  function move(px, py, now) {
    if (over) return 'ignore'
    const dx = Math.abs(px - x)
    const dy = Math.abs(py - y)
    const distance = Math.hypot(dx, dy)
    farthest = Math.max(farthest, distance)
    if (dragging) return 'drag'
    if ((held(now) && distance >= STILL_PX) || (dx >= SIDEWAYS_PX && dx >= dy)) {
      dragging = true
      return 'start'
    }
    if (dy > dx && dy >= SWIPE_PX) {
      over = true
      return 'scroll'
    }
    if (now - at < HOLD_MS && distance > STILL_PX) drifted = true
    return 'wait'
  }

  function release() {
    const result = over ? 'ignore' : dragging && farthest >= TAP_PX ? 'drop' : 'tap'
    over = true
    return result
  }

  function cancel() {
    over = true
  }

  return {
    pointerId,
    move,
    release,
    cancel,
    /** Whether a touchmove now must be kept from scrolling the pane. */
    blocksScroll: (now) => !over && (dragging || held(now))
  }
}
