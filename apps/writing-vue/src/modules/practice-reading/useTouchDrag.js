import { onBeforeUnmount, watch } from 'vue'
import { isLanMode } from '../../utils/lan-mode.js'
import { createPressGesture } from './touchDragGesture.js'

// Finger and pen dragging on the tablet (LAN mode only). Native drag needs a
// long press there, which also selects text and opens the system menu, so the
// press is followed here and dropped through the same code as a mouse drop.

const ZONES = '.paragraph-dropzone, .match-dropzone, .drop-target-summary'
const SNAP_PX = 24
const EDGE_PX = 56
const LIFT_PX = 24

const clamp = (value, min, max) => Math.min(max, Math.max(min, value))

/**
 * `drag` is the answer logic: `sourceAt`, `targetFor`, `drop`, `clearSelection`.
 * A change in any of `resetOn` abandons the drag.
 */
export function useTouchDrag({ root, drag, resetOn }) {
  if (!isLanMode()) return { enabled: false, listeners: {} }
  let press = null

  function onPointerdown(event) {
    if (press || event.pointerType === 'mouse' || !event.isPrimary) return
    const source = drag.sourceAt(event.target)
    if (!source) return
    const { clientX: x, clientY: y } = event
    press = { ...source, x, y, ghost: null, zone: null, frame: 0,
      gesture: createPressGesture(event.pointerId, x, y, event.timeStamp) }
    // No native drag for this press; put back when it ends.
    source.element.draggable = false
    listen('addEventListener')
  }

  function listen(method) {
    window[method]('pointerdown', onSecondPointer, true)
    window[method]('pointermove', onPointermove)
    window[method]('pointerup', onPointerup)
    window[method]('pointercancel', onPointercancel)
    window[method]('keydown', onKeydown, true)
  }

  function onPointermove(event) {
    if (event.pointerId !== press.gesture.pointerId) return
    press.x = event.clientX
    press.y = event.clientY
    const step = press.gesture.move(press.x, press.y, event.timeStamp)
    if (step === 'scroll') return end()
    if (step === 'start') begin()
    if (step === 'start' || step === 'drag') follow()
  }

  function begin() {
    drag.clearSelection()
    const ghost = document.createElement('div')
    ghost.className = 'reading-drag-ghost'
    ghost.setAttribute('aria-hidden', 'true')
    ghost.textContent = press.payload.label
    root.value.parentElement.appendChild(ghost)
    press.ghost = ghost
    press.frame = requestAnimationFrame(autoScroll)
  }

  function follow() {
    const { ghost, x, y } = press
    const left = clamp(x - ghost.offsetWidth / 2, 4, window.innerWidth - ghost.offsetWidth - 4)
    const top = Math.max(4, y - ghost.offsetHeight - LIFT_PX)
    ghost.style.transform = `translate(${left}px, ${top}px)`
    hover()
  }

  function hover() {
    const zone = targetAt(press.x, press.y)
    if (zone === press.zone) return
    press.zone?.classList.remove('drag-over')
    zone?.classList.add('drag-over')
    press.zone = zone
  }

  function targetAt(x, y) {
    return drag.targetFor(press.payload, document.elementFromPoint(x, y)) || nearestZone(x, y)
  }

  function nearestZone(x, y) {
    let nearest = null
    let best = SNAP_PX
    for (const zone of root.value.querySelectorAll(ZONES)) {
      const box = zone.getBoundingClientRect()
      const nx = clamp(x, box.left + 1, box.right - 1)
      const ny = clamp(y, box.top + 1, box.bottom - 1)
      const gap = Math.hypot(x - nx, y - ny)
      if (!box.width || gap > best || drag.targetFor(press.payload, zone) !== zone) continue
      // A zone scrolled out of its pane is not on offer.
      if (!zone.contains(document.elementFromPoint(nx, ny))) continue
      nearest = zone
      best = gap
    }
    return nearest
  }

  /** The panes side by side, or the whole page when they are stacked. */
  function scrollerAt(x) {
    const page = root.value.parentElement
    return [...root.value.querySelectorAll('#left, #right'), page].find((area) => {
      const box = area.getBoundingClientRect()
      return x >= box.left && x <= box.right && area.scrollHeight > area.clientHeight
        && /auto|scroll/.test(getComputedStyle(area).overflowY)
    })
  }

  function scrollSpeed(area) {
    const box = area.getBoundingClientRect()
    // The stacked page keeps its part navigation stuck over the bottom edge.
    const nav = area === root.value.parentElement && area.querySelector('.practice-nav')
    const bottom = nav ? Math.min(box.bottom, nav.getBoundingClientRect().top) : box.bottom
    const over = Math.max(0, press.y - (bottom - EDGE_PX)) - Math.max(0, box.top + EDGE_PX - press.y)
    return clamp(over / 3, -14, 14)
  }

  function autoScroll() {
    const area = root.value && scrollerAt(press.x)
    if (area) {
      const before = area.scrollTop
      area.scrollTop += scrollSpeed(area)
      if (area.scrollTop !== before) hover()
    }
    press.frame = requestAnimationFrame(autoScroll)
  }

  function onPointerup(event) {
    if (event.pointerId !== press.gesture.pointerId) return
    if (press.gesture.release() !== 'drop') return end()
    const { payload } = press
    const target = root.value && targetAt(event.clientX, event.clientY)
    end()
    swallowClick()
    if (target) drag.drop(payload, target)
  }

  function onPointercancel(event) {
    if (event.pointerId === press.gesture.pointerId) end()
  }

  function onSecondPointer(event) {
    if (event.pointerId !== press.gesture.pointerId) end()
  }

  function onKeydown(event) {
    if (event.key === 'Escape') end()
  }

  /** The click that follows a drag must not select or clear anything. */
  function swallowClick() {
    const stop = (event) => {
      event.preventDefault()
      event.stopImmediatePropagation()
    }
    const release = () => {
      window.removeEventListener('click', stop, true)
      window.removeEventListener('pointerdown', release, true)
    }
    window.addEventListener('click', stop, true)
    window.addEventListener('pointerdown', release, true)
    setTimeout(release, 400)
  }

  function end() {
    if (!press) return
    press.gesture.cancel()
    cancelAnimationFrame(press.frame)
    press.ghost?.remove()
    press.zone?.classList.remove('drag-over')
    press.element.draggable = true
    press = null
    listen('removeEventListener')
  }

  watch(resetOn, end)
  onBeforeUnmount(end)

  return {
    enabled: true,
    // Bound to the workspace. `touchmove` must be there before the finger lands:
    // browsers ignore preventDefault from a listener added during the touch.
    listeners: {
      pointerdown: onPointerdown,
      touchmove(event) {
        if (press?.gesture.blocksScroll(event.timeStamp) && event.cancelable) event.preventDefault()
      },
      dragstartCapture(event) {
        if (!press) return
        event.preventDefault()
        event.stopPropagation()
      }
    }
  }
}
