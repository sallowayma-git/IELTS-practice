// Keep the Chinese meaning from leaking the English spelling.

const POS = new Set(['n', 'v', 'adj', 'adv', 'prep', 'pron', 'conj', 'num', 'art', 'int', 'abbr', 'pl', 'vt', 'vi', 'aux', 'modal', 'a', 'det', 'phr', 'pref'])
const ENGLISH = /[\p{Script=Latin}][\p{Script=Latin}\p{M}'’-]*(\.)?/gu

export function maskMeaning(text) {
  const masked = String(text ?? '').replace(ENGLISH, (match, dot) => {
    const bare = match.replace(/\.$/, '').toLowerCase()
    return dot && POS.has(bare) ? match : '***'
  })
  return masked.replace(/\*\*\*(?:[\s-]+\*\*\*)+/g, '***')
}

function escapePattern(text) {
  return text.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')
}

function inflections(base) {
  const forms = [base, `${base}s`, `${base}es`, `${base}ed`, `${base}ing`]
  if (base.endsWith('e')) forms.push(`${base}d`, `${base.slice(0, -1)}ing`)
  if (base.endsWith('y')) forms.push(`${base.slice(0, -1)}ies`, `${base.slice(0, -1)}ied`)
  if (/[^aeiou][aeiou][^aeiouwxy]$/.test(base)) {
    const last = base.slice(-1)
    forms.push(`${base}${last}ed`, `${base}${last}ing`)
  }
  return forms
}

// Only the first word of a phrase inflects ("take off" -> "took off" is out of scope, "takes off" is in).
function partPattern(part) {
  const [head, ...rest] = part.split(/[\s-]+/).filter(Boolean)
  const forms = inflections(head).map(escapePattern).sort((a, b) => b.length - a.length)
  return [`(?:${forms.join('|')})`, ...rest.map(escapePattern)].join('[\\s-]+')
}

function targetPattern(term) {
  const parts = String(term ?? '').split('/').map(part => part.trim().toLowerCase()).filter(Boolean)
  if (!parts.length) return null
  const body = parts.sort((a, b) => b.length - a.length).map(partPattern).join('|')
  return new RegExp(`(?<![\\p{L}])(?:${body})(?![\\p{L}])`, 'giu')
}

/** Segments of the example sentence: { text, hit }. Hidden hits become ___. */
export function exampleSegments(example, term, reveal) {
  const text = String(example ?? '')
  const pattern = targetPattern(term)
  if (!text || !pattern) return text ? [{ text, hit: false }] : []
  const segments = []
  let last = 0
  for (const match of text.matchAll(pattern)) {
    if (match.index > last) segments.push({ text: text.slice(last, match.index), hit: false })
    segments.push({ text: reveal ? match[0] : '___', hit: true })
    last = match.index + match[0].length
  }
  if (last < text.length) segments.push({ text: text.slice(last), hit: false })
  return segments
}
