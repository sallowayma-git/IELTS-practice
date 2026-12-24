// Turns a sideways swipe over text into a DOM Range. Touch events only, so a
// mouse never reaches it; an Apple Pencil or Android stylus does.
import { HOLD_MS, gestureDecision, nearSideEdge, wordEnd, wordStart } from './swipeSelectionCore.js'

const STUDY_EXTRAS = '.reading-explanation-card, .reading-group-explanation, .reading-question-explanation, .reading-question-explanation-list, [data-study-extra]'
/** Things a finger operates rather than marks. */
export const ANSWER_CONTROLS = 'input, textarea, select, button, a, audio, [draggable="true"], .drag-item, .draggable-word, .paragraph-dropzone, .match-dropzone, .drop-target-summary, .dropzone, [data-dropzone-clear]'
const IGNORED_STARTS = `${ANSWER_CONTROLS}, ${STUDY_EXTRAS}`
const START_REACH = 32
const SCROLL_ZONE = 48
const SCROLL_STEP = 10

export function viewportBox() {
  const view = window.visualViewport
  return view
    ? { left: view.offsetLeft, top: view.offsetTop, width: view.width, height: view.height }
    : { left: 0, top: 0, width: window.innerWidth, height: window.innerHeight }
}

function caretAt(x, y) {
  if (document.caretPositionFromPoint) {
    const spot = document.caretPositionFromPoint(x, y)
    return spot && { node: spot.offsetNode, offset: spot.offset }
  }
  const range = document.caretRangeFromPoint?.(x, y)
  return range && { node: range.startContainer, offset: range.startOffset }
}

function textCaretAt(x, y, root) {
  const caret = caretAt(x, y)
  if (caret?.node.nodeType !== Node.TEXT_NODE || !root.contains(caret.node)) return null
  return caret.node.parentElement.closest(STUDY_EXTRAS) ? null : caret
}

// Caret APIs answer with the nearest text even from blank space far away.
function isUnderFinger({ node, offset }, x, y) {
  const range = document.createRange()
  range.setStart(node, Math.max(0, offset - 1))
  range.setEnd(node, Math.min(node.length, offset + 1))
  return Array.from(range.getClientRects()).some(rect =>
    Math.hypot(Math.max(rect.left - x, 0, x - rect.right), Math.max(rect.top - y, 0, y - rect.bottom)) <= START_REACH)
}

function wordRange(anchor, focus) {
  const probe = document.createRange()
  probe.setStart(anchor.node, anchor.offset)
  const backwards = probe.comparePoint(focus.node, focus.offset) < 0
  const [first, last] = backwards ? [focus, anchor] : [anchor, focus]
  const range = document.createRange()
  range.setStart(first.node, wordStart(first.node.data, first.offset))
  range.setEnd(last.node, wordEnd(last.node.data, last.offset))
  return range
}

// Wide tables keep their own sideways scrolling.
function scrollsSideways(element, root) {
  for (let node = element; node && node !== root; node = node.parentElement) {
    if (node.scrollWidth > node.clientWidth + 1 && /auto|scroll/.test(getComputedStyle(node).overflowX)) return true
  }
  return false
}

function scrollPane(element) {
  for (let node = element; node; node = node.parentElement) {
    if (node.scrollHeight > node.clientHeight && /auto|scroll/.test(getComputedStyle(node).overflowY)) return node
  }
  return document.scrollingElement
}

// The part of the pane that is on screen.
function paneBox(pane) {
  const view = viewportBox()
  const rect = pane === document.scrollingElement ? null : pane.getBoundingClientRect()
  return {
    left: Math.max(view.left, rect?.left ?? view.left),
    right: Math.min(view.left + view.width, rect?.right ?? Infinity),
    top: Math.max(view.top, rect?.top ?? view.top),
    bottom: Math.min(view.top + view.height, rect?.bottom ?? Infinity)
  }
}

const clamp = (value, low, high) => Math.min(Math.max(value, low), high)

/**
 * rootFor(target) names the text area a touch may mark; accepts(range) vetoes it.
 * onStart / onMove / onSelect / onCancel follow one swipe, onTap a still touch.
 */
export function createSwipeSelection({ rootFor, accepts, onStart, onMove, onSelect, onCancel, onTap }) {
  let touch = null
  let frame = 0

  function eligibleRoot(target, x) {
    if (!(target instanceof Element) || nearSideEdge(x, window.innerWidth)) return null
    const root = rootFor(target)
    if (!root || target.closest(IGNORED_STARTS) || scrollsSideways(target, root)) return null
    return root
  }

  function start(event) {
    if (event.touches.length !== 1) return cancel()
    const { clientX: x, clientY: y } = event.touches[0]
    touch = { x, y, at: event.timeStamp, target: event.target, root: eligibleRoot(event.target, x), moved: false, selecting: false }
  }

  function begin() {
    const anchor = textCaretAt(touch.x, touch.y, touch.root)
    if (!anchor || !isUnderFinger(anchor, touch.x, touch.y) || !accepts(wordRange(anchor, anchor))) return false
    Object.assign(touch, { anchor, pane: scrollPane(touch.root), selecting: true })
    onStart()
    return true
  }

  function decide(event, point) {
    const decision = gestureDecision(point.x - touch.x, point.y - touch.y, event.timeStamp - touch.at)
    if (decision === 'pending') return
    touch.moved = true
    // A move the browser will not let us cancel is already scrolling.
    if (decision !== 'select' || !touch.root || !event.cancelable || !begin()) touch.root = null
  }

  function move(event) {
    if (!touch) return
    if (event.touches.length !== 1) return cancel()
    const point = { x: event.touches[0].clientX, y: event.touches[0].clientY }
    if (!touch.selecting) decide(event, point)
    if (!touch.selecting) return
    event.preventDefault()
    touch.point = point
    extend()
    if (!frame) autoScroll()
  }

  function extend() {
    const box = paneBox(touch.pane)
    const focus = textCaretAt(clamp(touch.point.x, box.left + 1, box.right - 1), clamp(touch.point.y, box.top + 1, box.bottom - 1), touch.root)
    if (!focus) return
    const range = wordRange(touch.anchor, focus)
    // The selection stops short of anything that may not be marked.
    if (!range.toString().trim() || !accepts(range)) return
    touch.range = range
    onMove(range)
  }

  function autoScroll() {
    frame = 0
    if (!touch?.selecting) return
    const box = paneBox(touch.pane)
    const step = touch.point.y < box.top + SCROLL_ZONE ? -SCROLL_STEP : touch.point.y > box.bottom - SCROLL_ZONE ? SCROLL_STEP : 0
    const before = touch.pane.scrollTop
    touch.pane.scrollTop += step
    if (touch.pane.scrollTop === before) return
    extend()
    frame = requestAnimationFrame(autoScroll)
  }

  function reset() {
    cancelAnimationFrame(frame)
    frame = 0
    const done = touch
    touch = null
    return done
  }

  function end(event) {
    const done = reset()
    if (!done) return
    if (!done.selecting) {
      if (!done.moved && event.timeStamp - done.at < HOLD_MS) onTap(done.target)
      return
    }
    event.preventDefault() // no click after a swipe
    if (done.range) onSelect(done.range, done.root)
    else onCancel()
  }

  function cancel() {
    if (reset()?.selecting) onCancel()
  }

  const listeners = [
    ['touchstart', start, { capture: true, passive: true }],
    ['touchmove', move, { capture: true, passive: false }],
    ['touchend', end, { capture: true, passive: false }],
    ['touchcancel', cancel, { capture: true, passive: true }]
  ]

  return {
    attach: () => listeners.forEach(args => document.addEventListener(...args)),
    detach: () => {
      cancel()
      listeners.forEach(args => document.removeEventListener(...args))
    }
  }
}
