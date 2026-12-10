/** Splits text into [{ text, hit }] so a search snippet can mark the matched words. */

const escapeRegExp = (value) => value.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')

export function highlightParts(text, query) {
  const source = String(text ?? '')
  const terms = String(query ?? '').trim().split(/\s+/).filter(Boolean)
  if (!terms.length || !source) return [{ text: source, hit: false }]
  const pattern = new RegExp(`(${terms.map(escapeRegExp).join('|')})`, 'gi')
  return source.split(pattern).filter(Boolean).map((part, index) => ({ text: part, hit: index % 2 === 1 }))
}
