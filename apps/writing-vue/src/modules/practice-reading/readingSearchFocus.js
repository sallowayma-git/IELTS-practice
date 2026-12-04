function normalized(text) {
  return String(text || '').trim().replace(/\s+/g, ' ')
}

function literalRegex(text, flags) {
  return new RegExp(text.replace(/[.*+?^${}()|[\]\\]/g, '\\$&'), flags)
}

export function searchParts(value, match) {
  const text = String(value || '')
  if (!match) return [{ text, highlight: false }]
  const parts = []
  let cursor = 0
  for (const found of text.matchAll(literalRegex(match, 'giu'))) {
    if (cursor < found.index) parts.push({ text: text.slice(cursor, found.index), highlight: false })
    parts.push({ text: found[0], highlight: true })
    cursor = found.index + found[0].length
  }
  if (cursor < text.length) parts.push({ text: text.slice(cursor), highlight: false })
  return parts
}

// Match the backend's locator IDs for imported blocks and question groups.
export function readingSearchId(id, index) {
  return typeof id === 'string' && id && new TextEncoder().encode(id).length <= 128
    ? id
    : String(index + 1)
}

function matchingScope(root, locator) {
  const passage = /^passage\/(.+)\/([1-9]\d*)$/.exec(locator)
  if (passage) {
    const scope = [...root.querySelectorAll('.passage-html > [data-reading-search-block-id]')]
      .find(node => node.dataset.readingSearchBlockId === passage[1])
    return scope && { scope, ordinal: Number(passage[2]) }
  }
  const question = /^questionGroups\/(.+)\/(leadHtml|bodyHtml)\/([1-9]\d*)$/.exec(locator)
  if (question) {
    const group = [...root.querySelectorAll('#question-groups > [data-question-group-id]')]
      .find(node => node.dataset.questionGroupId === question[1])
    const scope = group?.querySelector(question[2] === 'leadHtml' ? '.group-lead' : '.group-body')
    return scope && { scope, ordinal: Number(question[3]) }
  }
  return null
}

const BLOCK_TAGS = new Set([
  'address', 'article', 'blockquote', 'dd', 'div', 'dt', 'h1', 'h2', 'h3', 'h4', 'h5', 'h6',
  'li', 'p', 'pre', 'section', 'tr'
])
const EXCLUDED_TAGS = new Set(['script', 'style', 'template', 'iframe', 'object', 'svg', 'textarea'])
const SPACED_TAGS = new Set(['td', 'th', 'option'])

// Recreate the backend's visible fragment boundaries before resolving a locator.
// The offsets retain real text nodes for CSS Highlights without editing the exam DOM.
function visibleFragments(scope) {
  const fragments = []
  let text = ''
  let offsets = []
  function append(character, offset) {
    if (/\s/.test(character)) {
      if (!text || text.endsWith(' ')) return
      character = ' '
    }
    text += character
    offsets.push(offset)
  }
  function finish() {
    const trimmed = text.trimEnd()
    if (trimmed) fragments.push({ text: trimmed, offsets: offsets.slice(0, trimmed.length) })
    text = ''
    offsets = []
  }
  function visit(node) {
    if (node.nodeType === Node.TEXT_NODE) {
      for (let i = 0; i < node.data.length; i++) append(node.data[i], { node, offset: i })
      return
    }
    if (node.nodeType !== Node.ELEMENT_NODE || EXCLUDED_TAGS.has(node.localName) || node.hidden
        || node.style?.display === 'none' || node.style?.contentVisibility === 'hidden'
        || ['hidden', 'collapse'].includes(node.style?.visibility)) return
    const block = BLOCK_TAGS.has(node.localName) || node.localName === 'br'
    if (block) finish()
    if (SPACED_TAGS.has(node.localName)) append(' ', offsets.at(-1))
    for (const child of node.childNodes) visit(child)
    if (block) finish()
  }
  for (const child of scope.childNodes) visit(child)
  finish()
  return fragments
}

function findInFragment(fragment, match, excerpt) {
  if (!fragment) return null
  const anchor = excerpt ? literalRegex(excerpt, 'iu').exec(fragment.text) : null
  if (excerpt && !anchor) return null
  const found = literalRegex(match, 'iu').exec(anchor ? anchor[0] : fragment.text)
  if (!found) return null
  const index = (anchor?.index || 0) + found.index
  return { start: fragment.offsets[index], end: fragment.offsets[index + found[0].length - 1] }
}

function findRange(fragments, ordinal, excerpt, match) {
  const current = fragments[ordinal - 1]
  const exact = findInFragment(current, match, excerpt)
  if (exact) return exact
  if (excerpt) {
    const unique = fragments.map(fragment => findInFragment(fragment, match, excerpt)).filter(Boolean)
    if (unique.length === 1) return unique[0]
  }
  const atOrdinal = findInFragment(current, match, '')
  if (atOrdinal) return atOrdinal
  const alternatives = fragments.map(fragment => findInFragment(fragment, match, '')).filter(Boolean)
  return alternatives.length === 1 ? alternatives[0] : null
}

export function focusReadingSearchMatch(root, query, revision) {
  const locator = typeof query.focusSearch === 'string' ? query.focusSearch : ''
  if (!locator || locator.length > 180 || !revision || query.focusRevision !== revision) return
  const location = matchingScope(root, locator)
  if (!location) return

  const excerpt = normalized(query.focusExcerpt).replace(/^…|…$/g, '')
  const match = normalized(query.focusText) || excerpt
  if (!match || match.length > 320) return
  const { scope, ordinal } = location
  const found = findRange(visibleFragments(scope), ordinal, excerpt, match)
  if (!found?.start || !found.end) return
  const { start, end } = found
  const range = scope.ownerDocument.createRange()
  range.setStart(start.node, start.offset)
  range.setEnd(end.node, end.offset + 1)
  const target = start.node.parentElement
  target.dataset.readingLibraryFocus = locator
  if (globalThis.Highlight && globalThis.CSS?.highlights) {
    CSS.highlights.set('reading-library-match', new Highlight(range))
  }
  target.scrollIntoView({ block: 'center' })
  return () => {
    delete target.dataset.readingLibraryFocus
    globalThis.CSS?.highlights?.delete('reading-library-match')
  }
}
