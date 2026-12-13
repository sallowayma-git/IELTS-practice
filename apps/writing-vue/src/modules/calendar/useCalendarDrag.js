import { onBeforeUnmount, shallowRef } from 'vue'
import { DAY_MINUTES, drawn, movedTo, patchFor, resized } from './calendarCore.js'

// Pointer work on the calendar: move a task, pull its edges, draw a new slot.
// Columns carry `data-cal-column="day"` (a whole day tall), untimed targets
// `data-cal-date="day"`. The dragged item itself is redrawn where it would land.

const START_PX = 5
const EDGE_PX = 40

/**
 * `find(key)` gives a draggable item or null, `save(item, patch)` stores a drop,
 * `draw(slot)` opens a new task for `{ day, start, end }`.
 * Returns `drag`: null or `{ key, item }`, the item as it would be.
 */
export function useCalendarDrag({ find, save, draw }) {
  const drag = shallowRef(null)
  let press = null
  let pointer = null
  let frame = 0

  const minuteIn = (column, y) => {
    const box = column.getBoundingClientRect()
    return ((y - box.top) / box.height) * DAY_MINUTES
  }

  function onPointerdown(event) {
    if (event.button || event.pointerType === 'touch' || press || drag.value) return
    const { target } = event
    const column = target.closest('[data-cal-column]')
    const node = target.closest('[data-cal-item]')
    const start = { x: event.clientX, y: event.clientY, column }
    if (node) {
      const item = find(node.dataset.calItem)
      if (!item) return
      const edge = target.closest('[data-cal-edge]')?.dataset.calEdge
      const grab = column && item.start !== null ? minuteIn(column, event.clientY) - item.start : 0
      press = { ...start, mode: edge || 'move', item, grab }
    } else {
      const place = target.closest('[data-cal-draw]')
      if (!place || target.closest('button')) return
      press = { ...start, mode: 'draw', day: place.dataset.calDraw, from: column ? minuteIn(column, event.clientY) : null }
    }
    listen(true)
  }

  function onMove(event) {
    pointer = { x: event.clientX, y: event.clientY }
    if (!drag.value && Math.hypot(pointer.x - press.x, pointer.y - press.y) < START_PX) return
    if (press.mode === 'draw' && !press.column) return
    if (!drag.value) {
      document.documentElement.classList.add('cl-dragging')
      frame = requestAnimationFrame(autoScroll)
    }
    drag.value = { key: press.item?.key || 'draft', item: landing() }
  }

  function landing() {
    const { mode, item, column } = press
    if (mode === 'draw') return { key: 'draft', kind: 'draft', day: press.day, ...drawn(press.from, minuteIn(column, pointer.y)) }
    if (mode !== 'move') return resized(item, mode, minuteIn(column, pointer.y))
    const target = document.elementFromPoint(pointer.x, pointer.y)?.closest('[data-cal-column], [data-cal-date]')
    if (!target) return drag.value?.item || item
    if (target.dataset.calColumn) return movedTo(item, target.dataset.calColumn, minuteIn(target, pointer.y) - press.grab)
    // A month cell changes the day only; the "no time" row also drops the time.
    const keepsTime = 'calKeepTime' in target.dataset
    return keepsTime ? { ...item, day: target.dataset.calDate } : movedTo(item, target.dataset.calDate, null)
  }

  async function onUp(event) {
    const { mode, item, day, from } = press
    const held = drag.value?.item
    stop()
    if (held) swallowClick()
    if (mode === 'draw') {
      drag.value = null
      const start = from === null ? null : Math.floor(from / 30) * 30
      draw({ ...(held || { day, start, end: start === null ? null : start + 30 }), x: event.clientX, y: event.clientY })
      return
    }
    const patch = held ? patchFor(item, held) : {}
    // It stays where it was dropped until the stored one is back.
    if (Object.keys(patch).length) await save(item, patch)
    drag.value = null
  }

  /** Near the top or bottom of a day the hours scroll along. */
  function autoScroll() {
    if (!press) return
    const area = press.column?.closest('.cal-scroll') || document.querySelector('.cal-scroll')
    if (area && pointer) {
      const box = area.getBoundingClientRect()
      const inside = pointer.y > box.top - EDGE_PX / 2
      const over = Math.max(0, pointer.y - (box.bottom - EDGE_PX)) - (inside ? Math.max(0, box.top + EDGE_PX - pointer.y) : 0)
      const before = area.scrollTop
      if (over) area.scrollTop += Math.max(-12, Math.min(12, over / 3))
      if (area.scrollTop !== before) drag.value = { ...drag.value, item: landing() }
    }
    frame = requestAnimationFrame(autoScroll)
  }

  function onKey(event) {
    if (event.key !== 'Escape') return
    event.preventDefault()
    event.stopPropagation()
    // The button is still down; letting go must not open the task.
    if (drag.value) window.addEventListener('pointerup', swallowClick, { once: true })
    cancel()
  }

  function stop() {
    listen(false)
    cancelAnimationFrame(frame)
    document.documentElement.classList.remove('cl-dragging')
    press = null
    pointer = null
  }

  function cancel() {
    stop()
    drag.value = null
  }

  function listen(on) {
    const change = on ? window.addEventListener : window.removeEventListener
    change('pointermove', onMove)
    change('pointerup', onUp)
    change('pointercancel', cancel)
    change('blur', cancel)
    change('keydown', onKey, true)
  }

  onBeforeUnmount(cancel)
  return { drag, onPointerdown }
}

/** The browser sends a click after the release; it must not open the task. */
function swallowClick() {
  const stop = (event) => { event.preventDefault(); event.stopPropagation() }
  window.addEventListener('click', stop, { capture: true, once: true })
  setTimeout(() => window.removeEventListener('click', stop, true))
}
