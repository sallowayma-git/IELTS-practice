// Local ports of the product's request signing and pure grading helpers.
// They used to be imported from the product bundle by minified export name,
// which broke on every redeploy. Behaviour matches the product page as of
// index-1ce49ad8.js (2026-12-05); vectors live in idictationBridge.test.mjs.

const IDICTATION_FALLBACK_KEY = 'idictation_2024'

// The product signs every JSON body: sort keys, join `k=v` with `&`
// (objects and arrays as JSON), HMAC-SHA256 with a key shipped in its bundle.
async function idictationSign(body, key) {
  const text = Object.keys(body).sort().map(name => {
    const value = body[name]
    return name + '=' + (value !== null && typeof value === 'object' ? JSON.stringify(value) : value)
  }).join('&')
  const encoder = new TextEncoder()
  const secret = await crypto.subtle.importKey('raw', encoder.encode(key), {name: 'HMAC', hash: 'SHA-256'}, false, ['sign'])
  const digest = await crypto.subtle.sign('HMAC', secret, encoder.encode(text))
  return [...new Uint8Array(digest)].map(byte => byte.toString(16).padStart(2, '0')).join('')
}

// Finds the HMAC key in the product entry source: the signer ends with
// `n=n.replace(/&$/,""),HMAC(n,KEY).toString(HEX)`; KEY is a literal or a
// `KEY="..."` binding. Returns null when the shape is not found.
function idictationSigningKey(source) {
  if (typeof source !== 'string') return null
  const call = /\.replace\(\/&\$\/,""\)\s*,\s*[\w$]+\(\s*[\w$]+\s*,\s*([\w$]+|"[^"\\]{1,64}")\s*\)\.toString\(/.exec(source)
  if (!call) return null
  if (call[1].startsWith('"')) return call[1].slice(1, -1)
  const name = call[1].replace(/\$/g, '\\$')
  const binding = new RegExp('(?:^|[^\\w$])' + name + '\\s*=\\s*"([^"\\\\]{1,64})"').exec(source)
  return binding ? binding[1] : null
}

const IDICTATION_FOLD = Object.fromEntries(('a:àáâãäåāăą e:èéêëēėęě i:ìíîïīį o:òóôõöøōő u:ùúûüūůű y:ýÿ n:ñńň ' +
  'c:çćč s:śšş z:źžż l:łľ d:ďđ r:ř t:ť ss:ß ae:æ oe:œ A:ÀÁÂÃÄÅĀĂĄ E:ÈÉÊËĒĖĘĚ I:ÌÍÎÏĪĮ O:ÒÓÔÕÖØŌŐ ' +
  'U:ÙÚÛÜŪŮŰ Y:ÝŸ N:ÑŃŇ C:ÇĆČ S:ŚŠŞ Z:ŹŽŻ L:ŁĽ D:ĎĐ R:Ř T:Ť AE:Æ OE:Œ')
  .split(' ').flatMap(group => {
    const [plain, accented] = group.split(':')
    return [...accented].map(char => [char, plain])
  }))

// Spelling answer folding: strip accents and punctuation; phrases compare
// without spaces.
function idictationFoldSpelling(value, compact) {
  return value.trim().split('').map(char => IDICTATION_FOLD[char] || char).join('')
    .replace(/[^\w\s'"]/g, ' ')
    .replace(/\s+/g, compact ? '' : ' ')
    .trim()
}

// Number answers: digits become words from the product dictionary, then
// spelled numbers are rewritten through the reverse map, longest first.
function idictationNormalizeNumbers(value, dictionary, reverse) {
  if (!value) return value
  let result = value.replace(/\b\d+\b/g, digits => dictionary[digits] || digits)
  for (const word of Object.keys(reverse).sort((a, b) => b.length - a.length)) {
    result = result.replace(new RegExp('\\b' + word + '\\b', 'gi'), reverse[word.toLowerCase()])
  }
  return result
}

const IDICTATION_DECIMAL = 'idictdecimaldot'
const IDICTATION_AUX = 'idictauxd'
const IDICTATION_IS_HAS = new Set(['he', 'here', 'how', 'it', 'she', 'that', 'there', 'what', 'where', 'who'])

function idictationWords(text = '') {
  const value = text.replace(/[‘’]/g, "'").replace(/(\d)\.(\d)/g, '$1' + IDICTATION_DECIMAL + '$2').toLowerCase()
    .replace(/[.,!?;:"()]/g, ' ').replace(/[^a-zA-Z0-9\s']/g, ' ').replace(/\s+/g, ' ').trim()
    .replace(new RegExp(IDICTATION_DECIMAL, 'g'), '.')
  return value ? value.split(/\s+/) : []
}

// Contraction-aware spellings of the word at `index` (and the next one).
function idictationForms(words, index) {
  const word = words[index]
  if (!word) return []
  const forms = []
  const add = (len, key) => {
    if (key && !forms.some(form => form.len === len && form.key === key)) forms.push({len, key})
  }
  add(1, word)
  if (word === "can't" || word === 'cannot') add(1, 'can not')
  else if (word === "won't") add(1, 'will not')
  else if (word === "shan't") add(1, 'shall not')
  else if (/^[a-z]+n't$/.test(word)) add(1, word.slice(0, -3) + ' not')
  else if (/^[a-z]+'m$/.test(word)) add(1, word.slice(0, -2) + ' am')
  else if (/^[a-z]+'re$/.test(word)) add(1, word.slice(0, -3) + ' are')
  else if (/^[a-z]+'ve$/.test(word)) add(1, word.slice(0, -3) + ' have')
  else if (/^[a-z]+'ll$/.test(word)) add(1, word.slice(0, -3) + ' will')
  else if (word === "let's") add(1, 'let us')
  else if (/^[a-z]+'d$/.test(word)) add(1, word.slice(0, -2) + ' ' + IDICTATION_AUX)
  else if (/^[a-z]+'s$/.test(word)) {
    const stem = word.slice(0, -2)
    if (IDICTATION_IS_HAS.has(stem)) { add(1, stem + ' is'); add(1, stem + ' has') }
  }
  const next = words[index + 1]
  if (!next) return forms
  if (['not', 'am', 'are', 'have', 'will'].includes(next)) add(2, word + ' ' + next)
  if (word === 'let' && next === 'us') add(2, 'let us')
  if (['would', 'had', 'did'].includes(next)) add(2, word + ' ' + IDICTATION_AUX)
  if (IDICTATION_IS_HAS.has(word) && (next === 'is' || next === 'has')) add(2, word + ' ' + next)
  return forms
}

// Whole-sentence score "0.00".."1.00": 1 - wordEditDistance / longerLength,
// where contractions and their expanded forms cost nothing.
function idictationSentenceScore(reference, answer) {
  const left = idictationWords(reference), right = idictationWords(answer)
  const cost = Array.from({length: left.length + 1}, () => Array(right.length + 1).fill(Infinity))
  cost[0][0] = 0
  for (let i = 0; i <= left.length; i++) {
    for (let j = 0; j <= right.length; j++) {
      const here = cost[i][j]
      if (!Number.isFinite(here)) continue
      if (i < left.length) cost[i + 1][j] = Math.min(cost[i + 1][j], here + 1)
      if (j < right.length) cost[i][j + 1] = Math.min(cost[i][j + 1], here + 1)
      if (i < left.length && j < right.length) cost[i + 1][j + 1] = Math.min(cost[i + 1][j + 1], here + 1)
      const rightForms = idictationForms(right, j)
      for (const a of idictationForms(left, i)) {
        for (const b of rightForms) {
          if (a.key === b.key) cost[i + a.len][j + b.len] = Math.min(cost[i + a.len][j + b.len], here)
        }
      }
    }
  }
  const longest = Math.max(left.length, right.length, 1)
  return Math.max(0, 1 - cost[left.length][right.length] / longest).toFixed(2)
}

function idictationClozeBlanks(details, categories) {
  const chars = Array.from(details.source_content)
  const tokens = new Map(details.tokens.map(token => [token.index, token]))
  const blanks = new Set()
  for (const candidate of details.candidates) {
    if (!Array.isArray(candidate.types) || !candidate.types.some(type => categories.includes(type))) continue
    const start = tokens.get(candidate.start_token)?.start, end = tokens.get(candidate.end_token)?.end
    if (!Number.isInteger(start) || !Number.isInteger(end) || start < 0 || end <= start || end > chars.length ||
        chars.slice(start, end).join('') !== candidate.exact) continue
    for (const token of details.tokens) {
      if (token.kind === 'word' && token.index >= candidate.start_token && token.index <= candidate.end_token) blanks.add(token.index)
    }
  }
  return blanks
}

// Cloze segments for a sentence: [{text}, {text, blank:true, id}, ...] or []
// when the cloze contract is missing, stale or inconsistent.
function idictationCloze(sentence, categories = []) {
  let details = sentence?.cloze_details
  if (typeof details === 'string') {
    try { details = JSON.parse(details) } catch { return [] }
  }
  if (details?.source_content !== sentence?.content || details?.schema_version !== 1 || details?.tokenizer_version !== 1 ||
      !Array.isArray(details.tokens) || !Array.isArray(details.candidates)) return []
  const chars = Array.from(details.source_content)
  const blanks = idictationClozeBlanks(details, categories)
  const segments = []
  let cursor = 0
  for (const token of details.tokens) {
    if (!blanks.has(token.index)) continue
    if (!Number.isInteger(token.start) || !Number.isInteger(token.end) || token.start < cursor || token.end <= token.start ||
        token.end > chars.length || chars.slice(token.start, token.end).join('') !== token.text) return []
    if (cursor < token.start) segments.push({text: chars.slice(cursor, token.start).join('')})
    segments.push({text: token.text, blank: true, id: String(token.index)})
    cursor = token.end
  }
  if (!segments.some(segment => segment.blank)) return []
  if (cursor < chars.length) segments.push({text: chars.slice(cursor).join('')})
  return segments
}
