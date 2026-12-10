import { isUtf16Boundary } from '@/utils/evaluation-result.js'

export const MAX_WRITING_FEEDBACK_BYTES = 64 * 1024

export function validEssayAnchor(essay, anchor) {
  if (!anchor) return false
  const { start, end, quote } = anchor
  return Number.isInteger(start) && Number.isInteger(end) &&
    start >= 0 && end > start && end <= essay.length &&
    isUtf16Boundary(essay, start) && isUtf16Boundary(essay, end) &&
    typeof quote === 'string' && Boolean(quote.trim()) && essay.slice(start, end) === quote
}

export function readEssaySelection(root, essay, selection = root?.ownerDocument.getSelection()) {
  if (!root || !selection?.rangeCount || selection.isCollapsed) return null
  const range = selection.getRangeAt(0)
  if (!root.contains(range.startContainer) || !root.contains(range.endContainer)) return null

  // Count the Tauri contract's UTF-16 code units even when a selection crosses marks.
  const prefix = root.ownerDocument.createRange()
  prefix.selectNodeContents(root)
  prefix.setEnd(range.startContainer, range.startOffset)
  const start = prefix.toString().length
  const quote = range.toString()
  const anchor = { start, end: start + quote.length, quote }
  return validEssayAnchor(essay, anchor) ? anchor : null
}
