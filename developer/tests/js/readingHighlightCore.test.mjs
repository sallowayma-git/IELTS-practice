import assert from 'node:assert/strict'
import {
  activeHighlightRoot,
  findSequentialTextMatch,
  normalizeComparableText,
  normalizeDictionaryLookupResult,
  normalizeHighlightSnapshot,
  matchesLegacyReadingAnchor
} from '../../../apps/writing-vue/src/modules/practice-reading/readingHighlightCore.js'

assert.equal(normalizeComparableText('  a   b\n'), 'a b')

const snapshot = normalizeHighlightSnapshot([
  {
    id: 'ann-1',
    scope: 'passage',
    text: '  hello  world ',
    kind: 'highlight',
    questionId: 'q1',
    startOffset: 10,
    endOffset: 21,
    before: 'xx',
    after: 'yy',
    occurrence: 2,
    mismatch: 'offset-shift'
  },
  { text: '' },
  null
], {
  normalizeQuestionId: (value) => String(value || '').trim().toLowerCase()
})

assert.equal(snapshot.length, 1)
assert.deepEqual(snapshot[0], {
  id: 'ann-1',
  scope: 'passage',
  text: 'hello world',
  kind: 'highlight',
  questionId: 'q1',
  startOffset: 10,
  endOffset: 21,
  before: 'xx',
  after: 'yy',
  occurrence: 2,
  createdAt: snapshot[0].createdAt,
  mismatch: 'offset-shift'
})
assert.ok(snapshot[0].createdAt)

const [repeated, note, invalid] = normalizeHighlightSnapshot([
  { scope: 'listening-2', text: 'expensive', secondary: true },
  { scope: 'questions', text: 'selection', kind: 'note', secondary: true },
  { scope: 'listening-5', text: 'other' }
])
assert.equal(repeated.scope, 'listening-2')
assert.equal(repeated.secondary, true)
assert.equal(note.secondary, undefined)
assert.equal(invalid.scope, 'unknown')

const paper = normalizeHighlightSnapshot([1, 2, 3].flatMap(part =>
  ['passage', 'questions'].map(root => ({ id: root + part, scope: root + '-' + part, text: 'same words' }))))
for (const part of [1, 2, 3]) {
  const visible = paper.filter(record => activeHighlightRoot(record.scope, part))
  assert.deepEqual(visible.map(record => record.id), ['passage' + part, 'questions' + part])
  assert.deepEqual(visible.map(record => activeHighlightRoot(record.scope, part)), ['passage', 'questions'])
}
assert.equal(activeHighlightRoot('listening-2', null), 'listening-2')
assert.equal(activeHighlightRoot('passage', 3), 'passage')
assert.equal(normalizeHighlightSnapshot([{ scope: 'passage-4', text: 'invalid' }])[0].scope, 'unknown')
const legacy = { before: 'this is', after: 'water' }
assert.equal(matchesLegacyReadingAnchor(legacy, 'this is clean water', 8, 13), true)
assert.equal(matchesLegacyReadingAnchor(legacy, 'that is clean water', 8, 13), false)
assert.equal(matchesLegacyReadingAnchor(legacy, 'this is clean air', 8, 13), false)
assert.equal(matchesLegacyReadingAnchor({ startOffset: 8 }, 'clean air', 0, 5), false)

const firstMatch = findSequentialTextMatch('alpha beta alpha beta', 'alpha', 0)
const secondMatch = findSequentialTextMatch('alpha beta alpha beta', 'alpha', firstMatch.nextCursor)
assert.deepEqual(firstMatch, { start: 0, end: 5, nextCursor: 5 })
assert.deepEqual(secondMatch, { start: 11, end: 16, nextCursor: 16 })
assert.equal(findSequentialTextMatch('alpha', 'missing', 0), null)

const missing = normalizeDictionaryLookupResult(null, 'alpha')
assert.equal(missing.found, false)
assert.equal(missing.term, 'alpha')
assert.equal(missing.sourceLabel, '本地词典')

const found = normalizeDictionaryLookupResult({
  found: true,
  term: 'beta',
  zh: '贝塔',
  en: 'definition',
  phonetic: 'ˈbiːtə',
  pos: 'n.',
  source: 'ecdict',
  license: 'MIT',
  parts: [
    { term: 'beta', zh: '贝塔', en: 'definition', phonetic: 'ˈbiːtə', pos: 'n.' }
  ]
}, 'fallback')
assert.equal(found.found, true)
assert.equal(found.term, 'beta')
assert.equal(found.parts.length, 1)
assert.equal(found.parts[0].term, 'beta')
assert.ok(found.sourceLine.includes('ECDICT'))

const buttonhole = {
  found: true, term: 'buttonhole', definition: 'n. 钮孔',
  payload: { english: 'n. a hole through which buttons are pushed' }
}
const lookup = normalizeDictionaryLookupResult(buttonhole, 'buttonhole')
assert.equal(lookup.meaning, buttonhole.definition)
assert.equal(lookup.definition, buttonhole.payload.english)
assert.equal(lookup.example, '')
const local = normalizeDictionaryLookupResult({ ...buttonhole, payload: null, example: 'A dictionary example.' })
assert.equal(local.definition, '')
assert.equal(local.example, 'A dictionary example.')
const englishOnly = normalizeDictionaryLookupResult({ ...buttonhole, definition: buttonhole.payload.english })
assert.equal(englishOnly.meaning, '')
assert.equal(englishOnly.definition, buttonhole.payload.english)

console.log('reading highlight core: ok')
