// The decisions behind marking by swipe on the tablet, without any DOM.

const SLOP = 10
const SIDEWAYS_RATIO = 1.5
// A finger resting this long belongs to the system long press.
export const HOLD_MS = 500
const SIDE_EDGE = 24
const MARGIN = 8
// Room for the selection handles below, and for the system menu above.
const NATIVE_GAP_BELOW = 40
const NATIVE_GAP_ABOVE = 64
const PREVIEW_GAP = 14

/** 'pending' until the finger has moved, then 'select' (mostly sideways) or 'scroll'. */
export function gestureDecision(dx, dy, elapsed) {
  if (elapsed > HOLD_MS) return 'scroll'
  if (Math.max(Math.abs(dx), Math.abs(dy)) < SLOP) return 'pending'
  return Math.abs(dx) >= Math.abs(dy) * SIDEWAYS_RATIO ? 'select' : 'scroll'
}

/** A start this close to the screen's side belongs to the system back gesture. */
export function nearSideEdge(x, width) {
  return x < SIDE_EDGE || x > width - SIDE_EDGE
}

const LETTER = /[\p{L}\p{N}\p{M}]/u
const JOINER = /['’\-‐‑]/

function inWord(text, index) {
  const char = text[index] || ''
  if (LETTER.test(char)) return true
  return JOINER.test(char) && LETTER.test(text[index - 1] || '') && LETTER.test(text[index + 1] || '')
}

/** Start of the word touched at this caret offset, or of the next one. */
export function wordStart(text, offset) {
  let at = offset
  if (!inWord(text, at) && inWord(text, at - 1)) at--
  while (at < text.length && !inWord(text, at)) at++
  while (at > 0 && inWord(text, at - 1)) at--
  return at
}

/** End of the word touched at this caret offset, or of the previous one. */
export function wordEnd(text, offset) {
  let at = offset
  if (!inWord(text, at - 1) && inWord(text, at)) at++
  while (at > 0 && !inWord(text, at - 1)) at--
  while (at < text.length && inWord(text, at)) at++
  return at
}

// The lowest rect; of equals the narrowest, so a whole-block rect never wins over its last line.
function lower(a, b) {
  if (Math.abs(a.bottom - b.bottom) <= 1) return b.width < a.width ? b : a
  return b.bottom > a.bottom ? b : a
}

/**
 * Where the selection bar goes, in layout viewport pixels: under the last visible
 * line, else above the first, else along the bottom. `native` means the system
 * selection (handles and menu) is on screen.
 */
export function placeSelectionBar(rects, view, barHeight, native) {
  const bottomEdge = view.top + view.height - MARGIN
  const pinned = bottomEdge - barHeight
  const lines = rects.filter(r => r.width > 0 && r.bottom > view.top && r.top < view.top + view.height)
  if (!lines.length) return { top: Math.round(pinned), centerX: view.left + view.width / 2, isAbove: false }
  const last = lines.reduce(lower)
  const centerX = last.left + last.width / 2
  const below = last.bottom + (native ? NATIVE_GAP_BELOW : PREVIEW_GAP)
  if (below + barHeight <= bottomEdge) return { top: Math.round(below), centerX, isAbove: false }
  const above = Math.min(...lines.map(r => r.top)) - barHeight - (native ? NATIVE_GAP_ABOVE : PREVIEW_GAP)
  if (above >= view.top + MARGIN) return { top: Math.round(above), centerX, isAbove: true }
  return { top: Math.round(pinned), centerX, isAbove: false }
}
