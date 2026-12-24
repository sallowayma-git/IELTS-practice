// Highlighting, notes and word lookup on the tablet (LAN mode). Built only by
// useReadingHighlights, and only when isLanMode(); the desktop never runs it.
import { nextTick, onScopeDispose, watch } from 'vue'
import { placeSelectionBar } from './swipeSelectionCore.js'
import { ANSWER_CONTROLS, createSwipeSelection, viewportBox } from './swipeSelection.js'
import './tablet-annotation.css'

const PREVIEW = 'lan-swipe-preview'
const BAR_HEIGHT = 61
const OWN_SURFACES = '#selbar, #review-highlight-dictionary-bubble'

export function useTabletAnnotation({
  roots, accepts, present, dismiss, currentRange, barVisible, barStyle, bubble,
  lookupRoot = /** @type {() => HTMLElement | null} */ (() => null),
  onLookup = /** @type {(range: Range) => void} */ (() => {})
}) {
  const page = document.documentElement
  // Painting with the Highlight API keeps the system's selection menu away.
  const canPaint = typeof Highlight !== 'undefined' && Boolean(window.CSS?.highlights)
  let marking = false // true while the page's highlight listeners are attached
  let pointer = 'mouse'
  let preview = null
  let tapped // 'highlight' | 'note' while the bar belongs to a tapped mark
  let frame = 0

  function paint(range) {
    if (!canPaint) {
      const selection = window.getSelection()
      selection.removeAllRanges()
      selection.addRange(range)
      return
    }
    preview = range
    window.CSS.highlights.set(PREVIEW, new Highlight(range))
  }

  function clearPreview() {
    if (preview) window.CSS.highlights.delete(PREVIEW)
    preview = null
  }

  function forget() {
    tapped = undefined
    clearPreview()
  }

  function close() {
    forget()
    dismiss()
  }

  const swipe = createSwipeSelection({
    accepts,
    rootFor: target => [...(marking ? roots() : []), lookupRoot()].find(root => root?.contains(target)),
    onStart() {
      close()
      window.getSelection()?.removeAllRanges()
    },
    onMove: paint,
    onCancel: close,
    onSelect(range, root) {
      paint(range)
      if (root === lookupRoot()) onLookup(range)
      else present(range)
    },
    onTap(target) {
      if (!target.closest?.(OWN_SURFACES)) close()
    }
  })

  // Touch only: a mouse selection keeps the desktop placement.
  function placeBar(range, measureAgain = true) {
    if (pointer === 'mouse') return false
    const view = viewportBox()
    const height = document.getElementById('selbar')?.offsetHeight
    const native = !preview && !window.getSelection()?.isCollapsed
    const spot = placeSelectionBar(Array.from(range.getClientRects()), view, height || BAR_HEIGHT, native)
    Object.assign(barStyle, {
      top: `${spot.top}px`,
      left: `${Math.round(spot.centerX - 110)}px`,
      centerX: spot.centerX,
      isAbove: spot.isAbove,
      tablet: { tapped, bounds: { left: view.left, width: view.width } }
    })
    barVisible.value = true
    // A hidden bar has no height yet.
    if (!height && measureAgain) nextTick(() => barVisible.value && placeBar(range, false))
    return true
  }

  /** While answering, tapping a mark opens the bar for it. */
  function openMark(mark, target) {
    if (pointer === 'mouse' || target.closest(ANSWER_CONTROLS)) return false
    // Inside a label the answer's own click follows this one and would close the bar.
    setTimeout(() => {
      if (!mark.isConnected) return
      const range = document.createRange()
      range.selectNodeContents(mark)
      tapped = mark.dataset.hlType
      paint(range)
      present(range, mark)
    })
    return true
  }

  /** A painted selection has no DOM selection, so selectionchange must not close it. */
  function keepsPreview(selection) {
    if (!preview) return false
    if (!selection || selection.isCollapsed) return true
    forget() // the system long press took over
    return false
  }

  function trackPointer(event) {
    pointer = event.pointerType
    // The coach reads the DOM selection, so give it one.
    if (preview && event.target.closest?.('#btnAskCoach')) {
      window.getSelection().removeAllRanges()
      window.getSelection().addRange(preview)
    }
  }

  function follow() {
    cancelAnimationFrame(frame)
    frame = requestAnimationFrame(() => {
      const range = currentRange()
      if (barVisible.value && range) placeBar(range, false)
    })
  }

  // The keyboard shrinks the visual viewport only; the note panels are laid out in it.
  function fitViewport() {
    const view = viewportBox()
    page.style.setProperty('--lan-vv-top', `${view.top}px`)
    page.style.setProperty('--lan-vv-height', `${view.height}px`)
    follow()
  }

  async function fitBubble() {
    await nextTick()
    const element = document.getElementById('review-highlight-dictionary-bubble')
    if (!bubble.visible || !element) return
    const view = viewportBox()
    bubble.top = Math.max(view.top + 8, Math.min(bubble.top, view.top + view.height - element.offsetHeight - 8))
    bubble.left = Math.max(view.left + 8, Math.min(bubble.left, view.left + view.width - element.offsetWidth - 8))
  }

  const listeners = [
    [document, 'pointerdown', trackPointer],
    [document, 'scroll', follow],
    [window.visualViewport || window, 'resize', fitViewport],
    [window.visualViewport || window, 'scroll', fitViewport]
  ]

  page.classList.add('lan-annotate')
  listeners.forEach(([on, type, handler]) => on.addEventListener(type, handler, true))
  swipe.attach()
  fitViewport()
  watch(barVisible, visible => { if (!visible) forget() }, { flush: 'sync' })
  watch(() => [bubble.visible, bubble.meaning], fitBubble)
  onScopeDispose(() => {
    swipe.detach()
    forget()
    cancelAnimationFrame(frame)
    listeners.forEach(([on, type, handler]) => on.removeEventListener(type, handler, true))
  })

  return {
    setMarking: value => { marking = value },
    placeBar,
    openMark,
    keepsPreview
  }
}
