import { computed, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { useTauriPreferences } from '@/composables/useTauriPreferences.js'
import {
  COACH_WINDOW_STEP,
  NO_MIN,
  clampRect,
  parseRect,
  resizeRect,
  sameRect,
  scaledMin,
  viewport
} from './coachWindowGeometry.js'

export { COACH_WINDOW_MIN, COACH_WINDOW_MARGIN, COACH_WINDOW_STEP, clampRect, resizeRect } from './coachWindowGeometry.js'

// Free-floating coach window: `desired` is the rect the learner chose (null =
// the CSS bottom-right dock); the displayed rect is that choice clamped to the
// current viewport, so shrinking the window never loses it.

export const COACH_WINDOW_KEY = 'readingCoach.window'
// The skin stacks the panes into the full-width sheet at this width.
export const COACH_WINDOW_WIDE_QUERY = '(min-width: 981px)'
const SAVE_DEBOUNCE_MS = 300
const IGNORED_DRAG_TARGETS = 'button, input, textarea, select, a'

export function useCoachWindow(panelRef, { isOpen = () => true } = {}) {
  const prefs = useTauriPreferences([COACH_WINDOW_KEY])
  const desired = ref(null)
  const wide = ref(true)
  const vp = ref({ w: 0, h: 0 })
  const scale = ref(1)
  let touched = false
  let gesture = null
  let saveTimer = 0
  let viewportFrame = 0
  let media = null

  const rect = computed(() => {
    if (!desired.value || !vp.value.w) return null
    return clampRect(desired.value, vp.value, scaledMin(scale.value))
  })
  // Mobile keeps the CSS sheet; the chosen rect simply sleeps there.
  const active = computed(() => wide.value && rect.value !== null)
  const style = computed(() => {
    if (!active.value) return null
    const { x, y, w, h } = rect.value
    return {
      left: `${x}px`,
      top: `${y}px`,
      width: `${w}px`,
      height: `${h}px`,
      right: 'auto',
      bottom: 'auto',
      maxHeight: 'none'
    }
  })

  function save() {
    window.clearTimeout(saveTimer)
    saveTimer = 0
    prefs.set(COACH_WINDOW_KEY, desired.value ? { ...desired.value } : null)
  }

  function scheduleSave() {
    window.clearTimeout(saveTimer)
    saveTimer = window.setTimeout(save, SAVE_DEBOUNCE_MS)
  }

  function measureScale() {
    const el = panelRef.value
    // The panel's font-size is 15 design pixels.
    const size = el ? parseFloat(window.getComputedStyle(el).fontSize) : 0
    if (size > 0) scale.value = size / 15
  }

  function snapshot() {
    if (rect.value) return { ...rect.value }
    const box = panelRef.value?.getBoundingClientRect()
    if (!box || !box.width) return null
    return clampRect({ x: box.left, y: box.top, w: box.width, h: box.height }, viewport(), NO_MIN)
  }

  function commit(next) {
    if (sameRect(next, desired.value)) return false
    touched = true
    desired.value = next
    return true
  }

  function endGesture() {
    gesture?.end()
  }

  // One pointer session. `compute(dx, dy)` maps travel to a rect; everything
  // the session needs lives in this closure, so a stale event can never leak
  // into the next gesture.
  function track(event, compute) {
    if (event.button > 0 || !wide.value) return
    endGesture()
    measureScale()
    vp.value = viewport()
    const start = snapshot()
    if (!start) return
    const el = event.currentTarget
    const pointerId = event.pointerId
    const origin = { x: event.clientX, y: event.clientY }
    const bodyStyle = document.body.style
    const previousSelect = bodyStyle.userSelect
    let pending = null
    let frame = 0
    let moved = false

    event.preventDefault()
    el.focus?.({ preventScroll: true })
    el.setPointerCapture?.(pointerId)
    bodyStyle.userSelect = 'none'

    const flush = () => {
      frame = 0
      if (!pending) return
      const next = clampRect(compute(start, pending.x - origin.x, pending.y - origin.y), vp.value, NO_MIN)
      pending = null
      if (commit(next)) moved = true
    }
    const move = (e) => {
      if (e.pointerId !== pointerId) return
      pending = { x: e.clientX, y: e.clientY }
      if (!frame) frame = window.requestAnimationFrame(flush)
    }
    const end = (e) => {
      if (e && e.pointerId !== undefined && e.pointerId !== pointerId) return
      el.removeEventListener('pointermove', move)
      el.removeEventListener('pointerup', end)
      el.removeEventListener('pointercancel', end)
      el.removeEventListener('lostpointercapture', end)
      window.cancelAnimationFrame(frame)
      flush()
      bodyStyle.userSelect = previousSelect
      if (el.hasPointerCapture?.(pointerId)) el.releasePointerCapture(pointerId)
      gesture = null
      if (moved) save()
    }
    el.addEventListener('pointermove', move)
    el.addEventListener('pointerup', end)
    el.addEventListener('pointercancel', end)
    el.addEventListener('lostpointercapture', end)
    gesture = { end }
  }

  function onHeaderPointerDown(event) {
    if (event.target.closest?.(IGNORED_DRAG_TARGETS)) return
    track(event, (start, dx, dy) => ({ ...start, x: start.x + dx, y: start.y + dy }))
  }

  function onHandlePointerDown(event, dir) {
    track(event, (start, dx, dy) => resizeRect(start, dir, dx, dy, vp.value, scaledMin(scale.value)))
  }

  const ARROWS = {
    ArrowLeft: [-1, 0],
    ArrowRight: [1, 0],
    ArrowUp: [0, -1],
    ArrowDown: [0, 1]
  }

  // Arrows move the window, Shift+arrows grow or shrink it from the bottom-right.
  function onHeaderKeydown(event) {
    const dir = ARROWS[event.key]
    if (!dir || event.target !== event.currentTarget || !wide.value) return
    vp.value = viewport()
    measureScale()
    const start = snapshot()
    if (!start) return
    event.preventDefault()
    const [dx, dy] = dir.map((n) => n * COACH_WINDOW_STEP)
    const next = event.shiftKey
      ? resizeRect(start, 'se', dx, dy, vp.value, scaledMin(scale.value))
      : { ...start, x: start.x + dx, y: start.y + dy }
    if (commit(clampRect(next, vp.value, NO_MIN))) scheduleSave()
  }

  function reset() {
    endGesture()
    touched = true
    if (!desired.value) return
    desired.value = null
    save()
  }

  function onHeaderDoubleClick(event) {
    if (event.target.closest?.(IGNORED_DRAG_TARGETS)) return
    reset()
  }

  function syncWide() {
    wide.value = media ? media.matches : true
    if (!wide.value) endGesture()
  }

  // Window resizes only re-clamp the display, once per frame.
  function onViewportResize() {
    if (viewportFrame) return
    viewportFrame = window.requestAnimationFrame(() => {
      viewportFrame = 0
      vp.value = viewport()
      measureScale()
    })
  }

  // A choice made before preferences hydrated wins over the stored one.
  watch(prefs.ready, (ready) => {
    if (ready && !touched && !desired.value) desired.value = parseRect(prefs.get(COACH_WINDOW_KEY, null))
  }, { immediate: true })

  watch(isOpen, (open) => {
    if (!open) endGesture()
  })

  onMounted(() => {
    vp.value = viewport()
    measureScale()
    media = typeof window.matchMedia === 'function' ? window.matchMedia(COACH_WINDOW_WIDE_QUERY) : null
    syncWide()
    media?.addEventListener?.('change', syncWide)
    window.addEventListener('resize', onViewportResize)
  })

  onBeforeUnmount(() => {
    endGesture()
    media?.removeEventListener?.('change', syncWide)
    window.removeEventListener('resize', onViewportResize)
    window.cancelAnimationFrame(viewportFrame)
    if (saveTimer) save()
  })

  return {
    rect,
    style,
    active,
    wide,
    onHeaderPointerDown,
    onHeaderKeydown,
    onHeaderDoubleClick,
    onHandlePointerDown,
    reset
  }
}

export default useCoachWindow
