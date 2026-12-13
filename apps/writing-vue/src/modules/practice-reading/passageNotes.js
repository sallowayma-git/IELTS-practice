const normalizeText = value => String(value || '').replace(/\s+/g, ' ').trim()

function paragraphNumber(token) {
  if (/^\d+$/.test(token)) return Number(token)
  if (/^[A-Z]$/.test(token)) return token.charCodeAt(0) - 64
  const digits = '零一二三四五六七八九'
  if (token === '十') return 10
  if (token.includes('十')) {
    const [tens, ones] = token.split('十')
    return (tens ? digits.indexOf(tens) : 1) * 10 + (ones ? digits.indexOf(ones) : 0)
  }
  return digits.indexOf(token)
}

export function passageNoteRange(label) {
  const match = normalizeText(label).match(/^(?:Paragraph\s+|段落\s*|第\s*)([A-Z]|\d+|[一二三四五六七八九十]+)(?:\s*[-–—至]\s*([A-Z]|\d+|[一二三四五六七八九十]+))?(?:\s*段)?(?:\s*[（(].*[）)])?$/i)
  if (!match) return null
  const start = paragraphNumber(match[1].toUpperCase())
  const end = paragraphNumber((match[2] || match[1]).toUpperCase())
  return start > 0 && end >= start && end <= 100 ? { start, end } : null
}

function paragraphLabel(node) {
  const labelled = node.matches('[data-paragraph]') ? node : node.querySelector('[data-paragraph]')
  const explicit = labelled?.getAttribute('data-paragraph') || node.id.match(/^para(?:graph)?[-_]([A-Z]|\d+)$/i)?.[1]
  if (explicit) return explicit.toUpperCase()
  const paragraph = node.matches('p') ? node : node.querySelector('p')
  const marker = paragraph?.querySelector('strong, b, .paragraph-label')
  const text = normalizeText(marker?.textContent).replace(/[.:：]$/, '')
  if (!marker || !/^[A-Z]$/.test(text)) return ''
  const before = node.ownerDocument.createRange()
  before.selectNodeContents(paragraph)
  before.setEndBefore(marker)
  return normalizeText(before.toString()) ? '' : text
}

function passageParagraphs(root) {
  return [...root.querySelectorAll('.paragraph-wrapper, p')]
    .filter(node => !node.closest('[data-study-extra]'))
    .filter(node => !node.matches('p') || !node.closest('.paragraph-wrapper'))
    .filter(node => {
      const text = normalizeText(node.textContent)
      if (!text || /^(?:You should spend|Read the (?:passage|text).*Questions|\*)/i.test(text)) return false
      // Subtitles use paragraph tags in some local sources; they are not body paragraphs.
      const subtitle = node.matches('p') && (node.matches('.italic, .subtitle')
        || (node.children.length === 1 && node.firstElementChild.matches('i, em')
          && normalizeText(node.firstElementChild.textContent) === text))
      return !subtitle
    })
    .map(node => ({ node, label: paragraphLabel(node), blockId: node.closest('.passage-block')?.dataset.blockId }))
}

function matchNote(note, notes, paragraphs, anchors) {
  const pool = note.paragraphId ? anchors : paragraphs
  const candidates = note.blockId ? pool.filter(p => p.blockId === note.blockId) : pool
  if (note.paragraphId) {
    const found = candidates.filter(p => p.node.id === note.paragraphId)
    return found.length === 1 ? found : []
  }
  if (normalizeText(note.sourceText)) {
    const text = normalizeText(note.sourceText)
    const found = anchors.filter(p => (!note.blockId || p.blockId === note.blockId)
      && normalizeText(p.node.textContent) === text)
    if (found.length) return found.length === 1 ? found : []
  }
  const range = passageNoteRange(note.label)
  if (!range) return []
  const scopedNotes = note.blockId ? notes.filter(n => n.blockId === note.blockId) : notes
  const covered = new Set(scopedNotes.flatMap(n => {
    const r = passageNoteRange(n.label)
    return r ? Array.from({ length: r.end - r.start + 1 }, (_, index) => r.start + index) : []
  }))
  // Legacy unlabelled sources need a complete sequence within one passage block.
  const ordinal = new Set(candidates.map(p => p.blockId)).size === 1
    && !candidates.some(p => p.label) && covered.size === candidates.length
    && [...covered].every(number => number <= candidates.length)
  const result = []
  for (let number = range.start; number <= range.end; number++) {
    const found = ordinal ? [candidates[number - 1]]
      : candidates.filter(p => p.label && paragraphNumber(p.label) === number)
    if (found.length !== 1) return []
    result.push(found[0])
  }
  return result
}

/** Attach only proven matches. Never zip notes against DOM positions or replace original nodes. */
export function mountPassageNotes(root, notes) {
  root.querySelectorAll('[data-reading-inline-note]').forEach(node => node.remove())
  if (!notes.length) return []
  const paragraphs = passageParagraphs(root)
  // Explicit source anchors also address subtitles and footnotes. Keep them out
  // of legacy ordinal matching, where they would shift every following paragraph.
  const anchors = [...root.querySelectorAll('p, h4, h5, .paragraph-wrapper[id]')]
    .filter(node => !node.closest('[data-study-extra]'))
    .map(node => ({ node, blockId: node.closest('.passage-block')?.dataset.blockId }))
  const matches = notes.map(note => matchNote(note, notes, paragraphs, anchors))
  const owners = new Map()
  matches.flat().forEach(p => owners.set(p.node, (owners.get(p.node) || 0) + 1))
  const unmatched = []
  notes.forEach((note, index) => {
    const match = matches[index]
    if (!match.length || match.some(p => owners.get(p.node) !== 1)) {
      unmatched.push(note)
      return
    }
    const card = root.ownerDocument.createElement('div')
    card.className = 'reading-explanation-card reading-passage-explanation'
    card.setAttribute('data-reading-inline-note', '')
    card.setAttribute('data-study-extra', '')
    for (const [key, value] of [['label', note.label], ['text', note.text]]) {
      const content = root.ownerDocument.createElement('div')
      content.className = `reading-explanation-card__${key}`
      content.textContent = value
      card.append(content)
    }
    match.at(-1).node.after(card)
  })
  return unmatched
}
