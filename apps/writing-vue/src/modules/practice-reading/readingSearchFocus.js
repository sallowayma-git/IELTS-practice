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

function matchingScope(root, locator) {
  const passage = /^passage\/(.+)\/[1-9]\d*$/.exec(locator)
  if (passage) {
    return [...root.querySelectorAll('[data-block-id]')].find(node => node.dataset.blockId === passage[1])
  }
  const question = /^questionGroups\/(.+)\/(leadHtml|bodyHtml)\/[1-9]\d*$/.exec(locator)
  if (question) {
    const group = [...root.querySelectorAll('[data-question-group-id]')].find(node => node.dataset.questionGroupId === question[1])
    return group?.querySelector(question[2] === 'leadHtml' ? '.group-lead' : '.group-body')
  }
  return null
}

function visibleCharacters(scope) {
  const walker = scope.ownerDocument.createTreeWalker(scope, NodeFilter.SHOW_TEXT, {
    acceptNode: node => node.parentElement?.closest('[hidden], script, style, template, textarea')
      ? NodeFilter.FILTER_REJECT : NodeFilter.FILTER_ACCEPT
  })
  let text = ''
  const offsets = []
  while (walker.nextNode()) {
    const node = walker.currentNode
    for (let i = 0; i < node.data.length; i++) {
      const character = node.data[i]
      if (/\s/.test(character)) {
        if (!text || text.endsWith(' ')) continue
        text += ' '
      } else {
        text += character
      }
      offsets.push({ node, offset: i })
    }
  }
  return { text, offsets }
}

export function focusReadingSearchMatch(root, query, revision) {
  const locator = typeof query.focusSearch === 'string' ? query.focusSearch : ''
  if (!locator || locator.length > 180 || !revision || query.focusRevision !== revision) return
  const scope = matchingScope(root, locator)
  if (!scope) return

  const excerpt = normalized(query.focusExcerpt).replace(/^…|…$/g, '')
  const match = normalized(query.focusText) || excerpt
  if (!match || match.length > 320) return
  const { text, offsets } = visibleCharacters(scope)
  const segment = excerpt && literalRegex(excerpt, 'iu').exec(text)
  const inSegment = segment && literalRegex(match, 'iu').exec(segment[0])
  const found = inSegment || literalRegex(match, 'iu').exec(text)
  if (!found) return

  const index = (inSegment ? segment.index : 0) + found.index
  const start = offsets[index]
  const end = offsets[index + found[0].length - 1]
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
