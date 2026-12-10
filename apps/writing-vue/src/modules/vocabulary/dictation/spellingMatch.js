// Mirror of the Rust grader. Keep both in step through developer/tests/fixtures/spelling_match_cases.json.

const EXTRAS = [['ß', 'ss'], ['æ', 'ae'], ['œ', 'oe'], ['ø', 'o'], ['ł', 'l'], ['đ', 'd'], ['ı', 'i'], ['ð', 'd'], ['þ', 'th']]

export function normalizeSpelling(value) {
  let text = String(value ?? '').toLowerCase().normalize('NFKD').replace(/\p{M}/gu, '')
  text = text.replace(/[\u2018\u2019\u02bc]/g, "'")
  for (const [letter, plain] of EXTRAS) text = text.replaceAll(letter, plain)
  return text.replace(/[^a-z0-9\s']/g, ' ').replace(/\s+/g, ' ').trim()
}

function comparable(expected, input) {
  if (!expected.includes(' ')) return [expected, input]
  return [expected.replace(/ /g, ''), input.replace(/ /g, '')]
}

/** "a/b" accepts a or b only; a term without "/" accepts itself. */
export function acceptedSpellings(term) {
  const text = String(term ?? '')
  if (!text.includes('/')) return [text]
  return text.split('/').filter(part => part.trim())
}

/** Youdao answers 500 for "a/b"; audio and speech use the first variant. */
export const spokenTerm = term => String(term ?? '').split('/')[0].trim()

/** What a chosen option's term is graded as: its first accepted variant. */
export function choiceAnswerText(term) {
  return acceptedSpellings(term).find(part => part.trim())?.trim() ?? String(term ?? '')
}

export function spellingMatches(expected, input) {
  const typed = normalizeSpelling(input)
  if (!typed) return false
  return acceptedSpellings(expected).some((candidate) => {
    const [want, got] = comparable(normalizeSpelling(candidate), typed)
    return want !== '' && want === got
  })
}
