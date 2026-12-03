// The original Atlas collector matches the first misspelled token in the first
// accepted answer that matches. Keep this detector separate from persistence.
const PROPER_NOUN_STOPWORDS = new Set([
  'cambridge', 'oxford', 'london', 'sydney', 'melbourne', 'canada', 'australia',
  'britain', 'america', 'europe', 'asia', 'africa', 'nasa', 'nesa', 'ielts'
])

let lexiconPromise
export function loadListeningSpellingLexicon() {
  lexiconPromise ??= import('../../../../../assets/wordlists/ielts_core.json')
    .then(({ default: entries }) => new Set(entries.map(entry => normalizeToken(entry.word)).filter(Boolean)))
    .catch(error => {
      lexiconPromise = undefined
      throw error
    })
  return lexiconPromise
}

function cleanAnswerText(text) {
  return String(text ?? '')
    .replace(/[“”]/g, '"')
    .replace(/[‘’]/g, "'")
    .replace(/[—–]/g, '-')
    .replace(/\s+/g, ' ')
    .replace(/^[\s"'.,;:!?()[\]{}]+|[\s"'.,;:!?()[\]{}]+$/g, '')
    .trim()
}

function normalizeToken(token) {
  return cleanAnswerText(token).toLowerCase().replace(/^[^a-z]+|[^a-z]+$/g, '').replace(/[^a-z'-]/g, '')
}

function extractAcceptedAnswers(values) {
  const candidates = new Map()
  for (const value of values) {
    if (value == null || Array.isArray(value)) continue
    for (const part of String(value).split(/\s*(?:\/|\||;)\s*/)) {
      const clean = cleanAnswerText(part)
      const key = clean.toLowerCase()
      if (key && !candidates.has(key)) candidates.set(key, clean)
    }
  }
  return [...candidates.values()]
}

function extractAnswerTokens(text) {
  return cleanAnswerText(text).split(/[\s,]+/).map(cleanAnswerText).filter(token => {
    if (token.length < 2 || token.length > 50 || /[^a-zA-Z\s'-]/.test(token)) return false
    const letters = token.replace(/[^A-Za-z]/g, '')
    return Boolean(letters) && !/^[A-Z]{2,4}$/.test(letters)
  })
}

function isLikelyProperNoun(text, normalized, lexicon) {
  if (PROPER_NOUN_STOPWORDS.has(normalized)) return true
  return lexicon.size > 0 && /^[A-Z][a-z]+(?:[-'][A-Z]?[a-z]+)*$/.test(text) && !lexicon.has(normalized)
}

function isInflectionVariant(input, correct) {
  const [shorter, longer] = input.length <= correct.length ? [input, correct] : [correct, input]
  return ['s', 'es', 'ed', 'ing'].some(suffix => longer === shorter + suffix) ||
    (shorter.endsWith('y') && longer === shorter.slice(0, -1) + 'ies') ||
    (shorter.endsWith('e') && (longer === shorter + 'd' || longer === shorter.slice(0, -1) + 'ing')) ||
    (shorter.endsWith('is') && longer === shorter.slice(0, -2) + 'es')
}

function editDistance(a, b) {
  const rows = Array.from({ length: a.length + 1 }, (_, i) =>
    Array.from({ length: b.length + 1 }, (_, j) => i === 0 ? j : j === 0 ? i : 0))
  for (let i = 1; i <= a.length; i++) {
    for (let j = 1; j <= b.length; j++) {
      rows[i][j] = Math.min(rows[i - 1][j] + 1, rows[i][j - 1] + 1,
        rows[i - 1][j - 1] + Number(a[i - 1] !== b[j - 1]))
      if (i > 1 && j > 1 && a[i - 1] === b[j - 2] && a[i - 2] === b[j - 1]) {
        rows[i][j] = Math.min(rows[i][j], rows[i - 2][j - 2] + 1)
      }
    }
  }
  return rows[a.length][b.length]
}

function isAdjacentTransposition(a, b) {
  if (a.length !== b.length) return false
  const first = [...a].findIndex((character, index) => character !== b[index])
  return first >= 0 && a[first] === b[first + 1] && a[first + 1] === b[first] &&
    a.slice(first + 2) === b.slice(first + 2)
}

function compareSpelling(input, correct, lexicon) {
  const a = normalizeToken(input)
  const b = normalizeToken(correct)
  if (!a || !b || a === b || /^[A-Z]{2,}$/.test(correct.replace(/[^A-Za-z]/g, '')) ||
      isLikelyProperNoun(correct, b, lexicon) || isInflectionVariant(a, b)) return null

  const length = Math.max(a.length, b.length)
  const threshold = length <= 3 ? 1 : length <= 5 ? 0.78 : length <= 8 ? 0.75 : 0.8
  const similarity = 1 - editDistance(a, b) / length
  if (similarity < threshold) return null
  return { reasonCode: isAdjacentTransposition(a, b) ? 'transpose' : 'edit', confidence: Number(similarity.toFixed(3)) }
}

function matchSpellingTokens(user, correct, lexicon) {
  const limit = correct.length === 1 ? user.length : Math.min(user.length, correct.length)
  for (let index = 0; index < limit; index++) {
    const term = correct.length === 1 ? correct[0] : correct[index]
    const result = compareSpelling(user[index], term, lexicon)
    if (result) return { ...result, term, userInput: user[index], tokenIndex: index }
  }
  return null
}

export function listeningSpellingTerms(rows, payload, lexicon = new Set()) {
  const known = lexicon instanceof Set ? lexicon : new Set(lexicon.map(entry =>
    normalizeToken(typeof entry === 'string' ? entry : entry?.word)).filter(Boolean))
  const answerKey = new Map(Object.entries(payload?.answerKey || {}).map(([id, answer]) => [id.toLowerCase(), answer]))
  const sections = new Map((payload?.questionGroups || []).flatMap(group =>
    (group.questionIds || []).map(id => [String(id).toLowerCase(), Number(group.section)])))
  const results = []
  for (const row of rows) {
    if (row.isCorrect !== false || !row.userAnswer) continue
    const questionId = String(row.questionId ?? '')
    if (!questionId) continue
    const id = questionId.toLowerCase()
    const answer = row.correctAnswer ?? answerKey.get(id)
    if (!answer) continue
    const accepted = Array.isArray(row.acceptedAnswers) ? row.acceptedAnswers : []
    // Atlas stores accepted alternatives as an array, while the old bridge
    // passed them separately from the displayed answer.
    const acceptedAnswers = extractAcceptedAnswers([...accepted, ...[answer].flat()])
    const userTokens = extractAnswerTokens(row.userAnswer)
    if (!userTokens.length) continue
    for (const canonicalAnswer of acceptedAnswers) {
      const correctTokens = extractAnswerTokens(canonicalAnswer)
      const match = matchSpellingTokens(userTokens, correctTokens, known)
      if (!match) continue
      const rawSection = Number(row.section ?? sections.get(id))
      const section = Number.isInteger(rawSection) && rawSection >= 1 && rawSection <= 4 ? rawSection : null
      const source = section === 1 || section === 4 ? `p${section}` : 'other'
      results.push({
        ...match, questionId, section, source, acceptedAnswers, canonicalAnswer,
        correctAnswer: cleanAnswerText(answer),
        mode: correctTokens.length > 1 ? 'phrase-token' : 'single-token',
        tags: source === 'other' ? ['listening-spelling'] : ['listening-spelling', `listening-spelling-${source}`]
      })
      break
    }
  }
  return results
}

export function accumulatedSpellingCount(current, imported) {
  const count = value => Number.isSafeInteger(value) && value > 0 ? value : 0
  return Math.min(Number.MAX_SAFE_INTEGER, count(current) + count(imported))
}

export function spellingPayloadFromReceipt(payload, receipt) {
  const answerKey = receipt?.review?.answerKey ?? payload?.answerKey
  return answerKey ? { ...payload, answerKey } : null
}
