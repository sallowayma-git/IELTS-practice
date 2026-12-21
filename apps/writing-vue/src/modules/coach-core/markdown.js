/**
 * Minimal, safe Markdown for coach answers.
 *
 * parseMarkdown() returns a plain block tree; nothing in it is HTML. The view
 * layer (MarkdownView.vue) turns the tree into VNodes, so every piece of text
 * reaches the DOM as a text node and raw HTML can never execute. Streaming-safe:
 * an unterminated fence is a code block that has not ended yet.
 *
 *   block  = { type: 'p'|'quote', inline } | { type: 'h', level: 3|4, inline }
 *          | { type: 'ul'|'ol', items: inline[] } | { type: 'pre', text }
 *   inline = Array<{ type: 'text'|'code'|'br', text? } | { type: 'strong'|'em', children }>
 */

const INLINE = /(`[^`\n]+`)|(\*\*[^*\n]+?\*\*)|(\*[^*\s][^*\n]*?\*)/g
const HEADING = /^(#{1,4})\s+(.*)$/
const BULLET = /^\s*[-*+]\s+(.*)$/
const ORDERED = /^\s*\d+[.)]\s+(.*)$/
const QUOTE = /^>\s?(.*)$/
const FENCE = /^\s*```/

export function parseInline(source) {
  const nodes = []
  let last = 0
  for (const match of source.matchAll(INLINE)) {
    if (match.index > last) nodes.push({ type: 'text', text: source.slice(last, match.index) })
    const [token, code, strong] = match
    if (code) nodes.push({ type: 'code', text: token.slice(1, -1) })
    else if (strong) nodes.push({ type: 'strong', children: parseInline(token.slice(2, -2)) })
    else nodes.push({ type: 'em', children: parseInline(token.slice(1, -1)) })
    last = match.index + token.length
  }
  if (last < source.length) nodes.push({ type: 'text', text: source.slice(last) })
  return nodes
}

/** Lines of one paragraph or quote: a soft line break becomes a <br>. */
function joinLines(lines) {
  return lines.flatMap((line, index) => {
    const nodes = parseInline(line)
    return index ? [{ type: 'br' }, ...nodes] : nodes
  })
}

function takeWhile(lines, start, test) {
  let end = start
  while (end < lines.length && test(lines[end])) end += 1
  return end
}

const isBlockStart = (line) =>
  HEADING.test(line) || QUOTE.test(line) || BULLET.test(line) || ORDERED.test(line) || FENCE.test(line)

function readList(lines, start, pattern) {
  const items = []
  let end = start
  while (end < lines.length) {
    const line = lines[end]
    const item = pattern.exec(line)
    if (item) items.push([item[1]])
    else if (items.length && line.trim() && /^\s+/.test(line)) items.at(-1).push(line.trim())
    else break
    end += 1
  }
  return { block: { type: pattern === BULLET ? 'ul' : 'ol', items: items.map((item) => joinLines(item)) }, end }
}

function readFence(lines, start) {
  let end = start + 1
  const body = []
  while (end < lines.length && !FENCE.test(lines[end])) body.push(lines[end++])
  return { block: { type: 'pre', text: body.join('\n') }, end: Math.min(end + 1, lines.length) }
}

function readBlock(lines, start) {
  const line = lines[start]
  const heading = HEADING.exec(line)
  if (heading) return { block: { type: 'h', level: heading[1].length >= 4 ? 4 : 3, inline: parseInline(heading[2]) }, end: start + 1 }
  if (FENCE.test(line)) return readFence(lines, start)
  if (BULLET.test(line)) return readList(lines, start, BULLET)
  if (ORDERED.test(line)) return readList(lines, start, ORDERED)
  if (QUOTE.test(line)) {
    const end = takeWhile(lines, start, (candidate) => QUOTE.test(candidate))
    const text = lines.slice(start, end).map((candidate) => QUOTE.exec(candidate)[1])
    return { block: { type: 'quote', inline: joinLines(text) }, end }
  }
  const end = takeWhile(lines, start + 1, (candidate) => candidate.trim() && !isBlockStart(candidate))
  return { block: { type: 'p', inline: joinLines(lines.slice(start, end).map((l) => l.trim())) }, end }
}

const CACHE_LIMIT = 200
const cache = new Map()

function parseBlocks(source) {
  const lines = source.replace(/\r\n?/g, '\n').split('\n')
  const blocks = []
  let index = 0
  while (index < lines.length) {
    if (!lines[index].trim()) { index += 1; continue }
    const { block, end } = readBlock(lines, index)
    blocks.push(block)
    index = end
  }
  return blocks
}

/** Cached: a streaming answer is re-parsed on every delta, and trees are never mutated. */
export function parseMarkdown(source) {
  const key = String(source ?? '')
  const hit = cache.get(key)
  if (hit) return hit
  const blocks = parseBlocks(key)
  if (cache.size >= CACHE_LIMIT) cache.delete(cache.keys().next().value)
  cache.set(key, blocks)
  return blocks
}
