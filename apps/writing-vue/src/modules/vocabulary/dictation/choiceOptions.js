// Meaning options for the two choice modes. Option 5 ("不知道") is added by the UI.

export const CHOICE_COUNT = 4

const POS_PREFIX = /^\s*(?:[a-z]{1,6}\.(?:\s*[/&,]\s*[a-z]{1,6}\.)*\s*)+/i
const PARENTHESES = /[（(][^）)]*[）)]/g

export function posOf(definition) {
  const match = String(definition ?? '').match(/^\s*([a-z]{1,6})\./i)
  return match ? match[1].toLowerCase() : ''
}

/** First sense of a definition without its POS prefix or parenthetical notes. */
export function firstSense(definition) {
  const raw = String(definition ?? '').trim()
  const sense = raw.split(/[；;\n]/).map(part => part.trim()).find(Boolean) || ''
  const cleaned = sense.replace(POS_PREFIX, '').replace(PARENTHESES, '').trim()
  return cleaned || sense || raw
}

export function shuffled(list, random = Math.random) {
  const copy = [...list]
  for (let i = copy.length - 1; i > 0; i--) {
    const j = Math.floor(random() * (i + 1))
    ;[copy[i], copy[j]] = [copy[j], copy[i]]
  }
  return copy
}

function distractors(target, pool, fallback, random) {
  const targetPos = posOf(target.definition)
  const correct = firstSense(target.definition)
  const seen = new Set([correct])
  const scored = []
  const rank = (items, base) => items.forEach((item) => {
    const text = firstSense(item.definition)
    if (item.id === target.id || !String(item.definition ?? '').trim() || seen.has(text)) return
    seen.add(text)
    scored.push({ item, text, score: base + (posOf(item.definition) === targetPos ? 0 : 1) + random() * 0.99 })
  })
  rank(pool, 0)
  rank(fallback, 2)
  return scored.sort((a, b) => a.score - b.score).slice(0, CHOICE_COUNT - 1)
}

function sameOrder(options, previous) {
  return Boolean(previous) && options.length === previous.length && options.every((option, i) => option.itemId === previous[i])
}

/**
 * -> [{ itemId, term, text, correct }]; `previous` is the last order of itemIds so a retry never repeats it.
 * `pool` is the round's words, `fallback` the rest of the library for tiny pools.
 */
export function buildChoices(target, pool, { fallback = [], previous = null, random = Math.random } = {}) {
  const wrong = distractors(target, pool, fallback, random)
  const options = [
    { itemId: target.id, term: target.term, text: firstSense(target.definition), correct: true },
    ...wrong.map(({ item, text }) => ({ itemId: item.id, term: item.term, text, correct: false }))
  ]
  let order = shuffled(options, random)
  for (let attempt = 0; attempt < 8 && options.length > 1 && sameOrder(order, previous); attempt++) {
    order = shuffled(options, random)
  }
  return order
}
