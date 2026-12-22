// pdf.js text items -> page text in reading order. PDF y grows upwards.

const median = (values) => [...values].sort((a, b) => a - b)[Math.floor((values.length - 1) / 2)] ?? 0

// A slanted watermark or a note set along the margin.
const isRotated = ({ transform: [a, b] }) => Math.abs(b) > Math.abs(a) * 0.2

function toBoxes(items) {
  return items
    .map((item) => ({
      text: item.str,
      x: item.transform[4],
      y: item.transform[5],
      width: item.width || 0,
      height: item.height || Math.abs(item.transform[3]) || 10
    }))
}

function toLines(boxes) {
  const lines = []
  for (const box of [...boxes].sort((a, b) => b.y - a.y || a.x - b.x)) {
    const line = lines[lines.length - 1]
    if (line && Math.abs(line.y - box.y) <= Math.max(2, box.height * 0.5)) line.boxes.push(box)
    else lines.push({ y: box.y, height: box.height, boxes: [box] })
  }
  return lines
}

function lineText(line) {
  let text = ''
  let end = null
  for (const box of line.boxes.sort((a, b) => a.x - b.x)) {
    const gap = end === null ? 0 : box.x - end
    if (gap > box.height * 2) text += '   '
    else if (gap > box.height * 0.2 && !text.endsWith(' ') && !box.text.startsWith(' ')) text += ' '
    text += box.text
    end = box.x + box.width
  }
  return text.trim()
}

const stepsOf = (lines) => lines.slice(1).map((line, index) => lines[index].y - line.y)

// A blank line marks a vertical gap, so paragraphs stay apart.
function render(lines) {
  const steps = stepsOf(lines)
  const usual = median(steps)
  return lines
    .map((line, index) => (index && steps[index - 1] > usual * 1.5 ? '\n' : '') + lineText(line))
    .join('\n')
}

// Runs of one line closer than a letter's height are one piece of text, so words
// set one by one, and a full-width line made of several runs, stay whole.
function toSegments(boxes) {
  return toLines(boxes).flatMap((line) => {
    const pieces = []
    for (const box of [...line.boxes].sort((a, b) => a.x - b.x)) {
      const piece = pieces[pieces.length - 1]
      const last = piece?.[piece.length - 1]
      if (last && box.x - (last.x + last.width) < last.height) piece.push(box)
      else pieces.push([box])
    }
    return pieces.map(toSegment)
  })
}

function toSegment(boxes) {
  const { x, y, height } = boxes[0]
  const end = Math.max(...boxes.map((box) => box.x + box.width))
  return { text: lineText({ boxes }), x, y, width: end - x, height }
}

const crosses = (box, x) => box.x < x - 1 && box.x + box.width > x + 1

// Prose fills its column; the cells of a table with three or more columns cannot
// all be this wide.
const PROSE_WIDTH = 0.27
const MIN_COLUMN_LINES = 3
const MIN_PROSE_LINES = 10

// The gutter of a two-column page, or null. Both sides must read like prose, so
// that a table is not read column by column. A table of two wide, wrapped columns
// looks the same as prose: those pages also go as a picture (pageSelection.js).
export function findGutter(boxes, pageWidth) {
  let best = null
  for (let x = pageWidth * 0.35; x <= pageWidth * 0.65; x += 2) {
    const count = boxes.filter((box) => crosses(box, x)).length
    const off = Math.abs(x - pageWidth / 2)
    if (!best || count < best.count || (count === best.count && off < best.off)) best = { x, count, off }
  }
  const prose = boxes.filter((box) => box.width >= pageWidth * PROSE_WIDTH && !crosses(box, best.x))
  const left = prose.filter((box) => box.x < best.x - 1).length
  const right = prose.length - left
  return Math.min(left, right) >= MIN_COLUMN_LINES && prose.length >= MIN_PROSE_LINES ? best.x : null
}

// Where a heading of the full-width text below the columns starts among the left
// lines: short lines under the right column's end, set off by a gap. Without the
// gap they are the end of a longer left column.
function headingStart(left, right, wide) {
  if (!right.length) return left.length
  const steps = stepsOf(left)
  const gap = median(steps) * 1.3
  const bottom = right[right.length - 1].y
  const below = left.findLastIndex((line) => line.y >= bottom || line.boxes.some((box) => box.width >= wide)) + 1
  const start = left.findIndex((_, index) => index >= Math.max(below, 1) && steps[index - 1] > gap)
  return start < 0 ? left.length : start
}

// Lines that cross the gutter (titles, full-width questions) split the page into
// bands; each band reads left column, then right.
function columnLines(boxes, gutter, wide) {
  const ordered = []
  let band = []
  const flush = (aboveFullWidth) => {
    const left = toLines(band.filter((box) => box.x < gutter - 1))
    const right = toLines(band.filter((box) => box.x >= gutter - 1))
    const heading = aboveFullWidth ? headingStart(left, right, wide) : left.length
    ordered.push(...left.slice(0, heading), ...right, ...left.slice(heading))
    band = []
  }
  for (const line of toLines(boxes)) {
    if (line.boxes.some((box) => crosses(box, gutter))) {
      flush(true)
      ordered.push(line)
    } else band.push(...line.boxes)
  }
  flush(false)
  return ordered
}

function layoutText(items, pageWidth) {
  const boxes = toSegments(toBoxes(items))
  const gutter = findGutter(boxes, pageWidth)
  return render(gutter === null ? toLines(boxes) : columnLines(boxes, gutter, pageWidth * PROSE_WIDTH))
}

// Rotated text would cut through the lines, so it follows them, unless the whole
// page is rotated.
export function pageText(items, pageWidth) {
  const written = items.filter((item) => item.str?.trim())
  const level = written.filter((item) => !isRotated(item))
  if (!level.length) return layoutText(written, pageWidth)
  const rotated = written.filter(isRotated).map((item) => item.str.trim()).join(' ')
  return [layoutText(level, pageWidth), rotated].filter(Boolean).join('\n')
}
