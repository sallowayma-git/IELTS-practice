// Pure window geometry for the coach: no Vue, no preferences, testable on its own.

export const COACH_WINDOW_MIN = { w: 300, h: 360 }
export const COACH_WINDOW_MARGIN = 8
export const COACH_WINDOW_STEP = 16
export const NO_MIN = { w: 1, h: 1 }

export function viewport() {
  return { w: window.innerWidth, h: window.innerHeight }
}

function clamp(value, min, max) {
  return Math.min(Math.max(value, min), Math.max(min, max))
}

export function scaledMin(scale = 1) {
  return { w: COACH_WINDOW_MIN.w * scale, h: COACH_WINDOW_MIN.h * scale }
}

/** Keep `rect` inside the viewport margins; sizes never drop below `min` unless the viewport is smaller. */
export function clampRect(rect, vp = viewport(), min = COACH_WINDOW_MIN) {
  const room = COACH_WINDOW_MARGIN * 2
  const maxW = Math.max(1, vp.w - room)
  const maxH = Math.max(1, vp.h - room)
  const w = clamp(rect.w, Math.min(min.w, maxW), maxW)
  const h = clamp(rect.h, Math.min(min.h, maxH), maxH)
  return {
    w,
    h,
    x: clamp(rect.x, COACH_WINDOW_MARGIN, vp.w - w - COACH_WINDOW_MARGIN),
    y: clamp(rect.y, COACH_WINDOW_MARGIN, vp.h - h - COACH_WINDOW_MARGIN)
  }
}

export function parseRect(value) {
  if (!value || typeof value !== 'object') return null
  const rect = { x: Number(value.x), y: Number(value.y), w: Number(value.w), h: Number(value.h) }
  return Object.values(rect).every(Number.isFinite) ? clampRect(rect, viewport(), COACH_WINDOW_MIN) : null
}

// One axis of a resize. The edge being dragged moves; the opposite edge is
// pinned, even when the minimum size cannot fit in the room that is left.
function axis(pos, size, delta, grabsNear, minSize, limit) {
  const margin = COACH_WINDOW_MARGIN
  if (grabsNear === null) return [pos, size]
  if (grabsNear) {
    const far = pos + size
    const room = far - margin
    const next = clamp(size - delta, Math.min(minSize, size, room), room)
    return [far - next, next]
  }
  const room = limit - margin - pos
  return [pos, clamp(size + delta, Math.min(minSize, size, room), room)]
}

/**
 * New rect for dragging handle `dir` (n s e w ne nw se sw) by (dx, dy) from
 * `start`. A rect that already starts below the minimum is never grown by the
 * gesture itself.
 */
export function resizeRect(start, dir, dx, dy, vp = viewport(), min = COACH_WINDOW_MIN) {
  const horizontal = dir.includes('w') ? true : dir.includes('e') ? false : null
  const vertical = dir.includes('n') ? true : dir.includes('s') ? false : null
  const [x, w] = axis(start.x, start.w, dx, horizontal, min.w, vp.w)
  const [y, h] = axis(start.y, start.h, dy, vertical, min.h, vp.h)
  return { x, y, w, h }
}

export const sameRect = (a, b) => a && b && a.x === b.x && a.y === b.y && a.w === b.w && a.h === b.h

