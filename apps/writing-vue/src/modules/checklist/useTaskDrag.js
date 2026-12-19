import { onBeforeUnmount, ref, shallowRef } from 'vue'
import { CHILD_INDENT, dropAction, resolveDrop, wantsNesting, withoutBlock } from './checklistCore.js'

// Dragging a task with the mouse: up and down sorts, leaning right snaps it
// under the task above. The list itself stays still; a floating copy follows
// the pointer and a line marks where the task will land.

/** Movement before a press becomes a drag, so a click stays a click. */
const START_PX = 5
const EDGE_PX = 44
const CONTROLS = '.cl-check, .cl-start, .cl-more, .cl-row[aria-busy="true"]'

/**
 * `groups()` and `view()` read the current list, `move(action)` saves a drop.
 * Returns `drag`: null, or `{ row, box, left, top, lean, line, drop }`.
 */
export function useTaskDrag({ root, groups, view, today, move, folded, subtasks }) {
  const drag = shallowRef(null)
  const press = ref(null)
  let pointer = null
  let frame = 0
  let settling = false

  function onPointerdown(event) {
    if (event.button || event.pointerType === 'touch' || press.value || settling || event.target.closest(CONTROLS)) return
    const node = event.target.closest('.cl-row')
    const group = groups().find((item) => item.key === event.target.closest('[data-group]')?.dataset.group)
    const row = group?.key !== 'closed' && group?.rows.find((item) => item.task.id === node?.dataset.studyId)
    if (!row) return
    const box = node.getBoundingClientRect()
    press.value = { row, key: group.key, box, x: event.clientX, y: event.clientY, nested: row.depth === 1 }
    listen(true)
  }

  function onMove(event) {
    pointer = { x: event.clientX, y: event.clientY }
    const { x, y } = press.value
    if (!drag.value && Math.hypot(pointer.x - x, pointer.y - y) < START_PX) return
    if (!drag.value) begin()
    update()
  }

  function begin() {
    document.documentElement.classList.add('cl-dragging')
    frame = requestAnimationFrame(autoScroll)
  }

  function update() {
    const start = press.value
    const shown = groups().filter((group) => group.key !== 'closed')
    const origin = shown.find((group) => group.key === start.key)
    const row = origin?.rows.find((item) => item.task.id === start.row.task.id)
    // The list refreshed and the task is gone.
    if (!row || row.task.occurrence !== start.row.task.occurrence) return finish()
    const travelled = row.depth * CHILD_INDENT + pointer.x - start.x
    start.nested = wantsNesting(travelled, start.nested)
    const spot = groupAt(shown, pointer.y)
    const locked = spot.key === 'overdue' && start.key !== 'overdue'
    const rows = withoutBlock(spot.rows, row.task.id)
    const nodes = rowNodes(spot.key)
    const drop = locked ? null : resolveDrop({
      rows, gap: gapAt(nodes, rows, pointer.y), task: row.task, nested: start.nested,
      hasChildren: subtasks(row.task.id).length > 0
    })
    const depth = drop ? drop.depth : row.depth
    const still = drop && spot.key === start.key && drop.parentId === (row.depth ? row.task.parentId : null)
      && drop.gap === origin.rows.indexOf(row)
    const listLeft = start.box.left - row.depth * CHILD_INDENT
    const snapped = depth * CHILD_INDENT
    drag.value = {
      row, key: spot.key,
      width: start.box.width + (row.depth - depth) * CHILD_INDENT,
      left: listLeft + snapped,
      top: start.box.top + pointer.y - start.y,
      // A little give before it lets go, so the snap can be felt.
      lean: Math.max(-7, Math.min(7, (travelled - snapped) * 0.25)),
      depth,
      hostId: depth ? drop?.parentId : null,
      line: drop && !still ? { left: listLeft + snapped, top: lineAt(spot, nodes, rows, drop.gap), width: start.box.width + (row.depth - depth) * CHILD_INDENT } : null,
      drop: still ? null : drop
    }
  }

  const sectionOf = (key) => root.value.querySelector(`[data-group="${key}"]`)

  // A folded group still has ordered rows for the drop anchor, but only its
  // heading has geometry. For a visible group, look up all its nodes at once.
  function rowNodes(key) {
    const nodes = new Map()
    if (folded.has(key)) return nodes
    for (const node of sectionOf(key).querySelectorAll('[data-study-id]')) nodes.set(node.dataset.studyId, node)
    return nodes
  }

  function groupAt(shown, y) {
    return shown.filter((group) => sectionOf(group.key).getBoundingClientRect().top <= y).at(-1) || shown[0]
  }

  function gapAt(nodes, rows, y) {
    if (!nodes.size) return rows.length
    const below = rows.findIndex((row) => {
      const box = nodes.get(row.task.id)?.getBoundingClientRect()
      return box?.height && y < box.top + box.height / 2
    })
    return below < 0 ? rows.length : below
  }

  function lineAt(group, nodes, rows, gap) {
    const above = nodes.get(rows[gap - 1]?.task.id)?.getBoundingClientRect()
    const below = nodes.get(rows[gap]?.task.id)?.getBoundingClientRect()
    if (above?.height) return above.bottom
    if (below?.height) return below.top
    return sectionOf(group.key).querySelector('.cl-group__head').getBoundingClientRect().bottom
  }

  /** Near the top or bottom edge the list scrolls along. */
  function autoScroll() {
    if (!press.value) return
    const area = scrollArea(root.value)
    if (area && pointer) {
      const box = area.getBoundingClientRect()
      const over = Math.max(0, pointer.y - (box.bottom - EDGE_PX)) - Math.max(0, box.top + EDGE_PX - pointer.y)
      const before = area.scrollTop
      if (over) area.scrollTop += Math.max(-14, Math.min(14, over / 3))
      if (area.scrollTop !== before) update()
    }
    frame = requestAnimationFrame(autoScroll)
  }

  async function onUp() {
    const { row, key } = press.value
    const held = drag.value
    const drop = held?.drop
    if (held) swallowClick()
    if (!drop) return finish()
    const spot = groups().find((group) => group.key === held.key)
    const origin = groups().find((group) => group.key === key)
    const current = origin?.rows.find((item) => item.task.id === row.task.id)
    if (!spot || !current || current.task.occurrence !== row.task.occurrence) return finish()
    stop()
    // Keep the copy in place until the list has the new order.
    settling = true
    try {
      await move(dropAction({ task: current.task, drop, key: held.key, view: view(), today: today(), rows: spot.rows }))
    } finally {
      settling = false
      drag.value = null
    }
  }

  function onKey(event) {
    if (event.key !== 'Escape') return
    event.preventDefault()
    event.stopPropagation()
    finish()
  }

  function stop() {
    listen(false)
    cancelAnimationFrame(frame)
    document.documentElement.classList.remove('cl-dragging')
    press.value = null
    pointer = null
  }

  function finish() {
    stop()
    drag.value = null
  }

  function listen(on) {
    const change = on ? window.addEventListener : window.removeEventListener
    change('pointermove', onMove)
    change('pointerup', onUp)
    change('pointercancel', finish)
    change('blur', finish)
    change('keydown', onKey, true)
  }

  onBeforeUnmount(finish)
  return { drag, onPointerdown }
}

/** The browser sends a click after the release; it must not open the task. */
function swallowClick() {
  const stop = (event) => { event.preventDefault(); event.stopPropagation() }
  window.addEventListener('click', stop, { capture: true, once: true })
  setTimeout(() => window.removeEventListener('click', stop, true))
}

function scrollArea(node) {
  for (let area = node; area; area = area.parentElement) {
    if (area.scrollHeight > area.clientHeight && /auto|scroll/.test(getComputedStyle(area).overflowY)) return area
  }
  return null
}
