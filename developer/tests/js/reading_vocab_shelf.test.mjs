import assert from 'node:assert/strict'
import test from 'node:test'
import { detachReadingShelfRecord, hasLegacyReadingSource, pickPassageWords, readingVocabularyTxtFilename, removeReadingShelfOccurrence, selectReadingShelfArticles } from '../../../apps/writing-vue/src/modules/vocabulary/readingVocabShelf.js'

const articles = Object.freeze([
  { id: 'p1-01', title: 'Tea', category: 'P1', sourceLabel: '内置题库', lastActivityAt: 100, terms: ['steep', 'shrub'] },
  { id: 'p3-05', title: 'Coral', category: 'P3', sourceLabel: '九分学长', lastActivityAt: 200, terms: [] },
  { id: 'p2-01', title: 'Volcano', category: 'P2', sourceLabel: '导入题库', lastActivityAt: 50, terms: ['lava'] }
])

test('passage suggestions only include whole, unsaved terms and sort by core frequency', () => {
  const lexicon = [
    { word: 'arc', freq: 1 }, { word: 'orchard', freq: 0.5 }, { word: 'eco-friendly', freq: 0.9 }, { word: 'willow', freq: 0.8 }
  ]
  const result = pickPassageWords(['An ECO-FRIENDLY orchard with a Willow.', 'Another orchard.'], lexicon, new Set(['willow']))
  assert.deepEqual(result.map(row => row.word), ['eco-friendly', 'orchard'])
})

test('reading exports use local dates and safe article titles', () => {
  assert.equal(readingVocabularyTxtFilename('  Tea /  Trade: 1900 ', new Date(2026, 11, 3, 0, 30)),
    '2026-12-03_Tea _ Trade_ 1900.txt')
})

test('shelf search includes article metadata and contained vocabulary', () => {
  for (const [query, id] of [['  shrUB  ', 'p1-01'], ['九分', 'p3-05'], ['p2', 'p2-01'], ['CORAL', 'p3-05']]) {
    assert.deepEqual(selectReadingShelfArticles(articles, { query }).map(article => article.id), [id])
  }
})

test('empty visited articles appear in recent order and may be filtered independently of sort', () => {
  const titles = (options) => selectReadingShelfArticles(articles, options).map(article => article.title)
  assert.deepEqual(titles(), ['Coral', 'Tea', 'Volcano'])
  assert.deepEqual(titles({ sort: 'words' }), ['Tea', 'Volcano', 'Coral'])
  assert.deepEqual(titles({ sort: 'title', hasWords: true }), ['Tea', 'Volcano'])
  assert.deepEqual(titles({ query: 'coral', hasWords: true }), [])
})

test('removing a final reading highlight prevents the first-source fallback without dropping manual membership', () => {
  const item = { id: 'w1', tags: ['reading'], sourceAssetId: 'p1-01' }
  const highlight = { id: 'anchor', itemId: item.id }
  const source = { manual: [item.id], occurrences: [highlight] }
  const next = removeReadingShelfOccurrence(source, highlight)
  assert.equal(hasLegacyReadingSource(item, 'p1-01', source), true)
  assert.equal(hasLegacyReadingSource(item, 'p1-01', next), false)
  assert.equal(hasLegacyReadingSource(item, 'p3-05', next), false)
  assert.deepEqual(next.occurrences, [])
  assert.deepEqual(next.manual, [item.id])
  assert.deepEqual(source.occurrences, [highlight])
})

test('removing an entire article fences its associations and clears its visit', () => {
  const source = Object.freeze({ lastVisitedAt: '2026-01-01T12:00:00Z',
    manual: ['w1'], removed: { undo: 'token' }, occurrences: [{ id: 'anchor', itemId: 'w2' }] })
  const withoutWord = detachReadingShelfRecord(source, ['w1'], false)
  assert.equal(withoutWord.lastVisitedAt, source.lastVisitedAt)
  assert.deepEqual(withoutWord.occurrences, source.occurrences)
  const removed = detachReadingShelfRecord(source, ['w1'], true)
  assert.equal(removed.shelfRemoved, true)
  assert.equal(removed.lastVisitedAt, null)
  assert.deepEqual(removed.manual, [])
  assert.deepEqual(removed.occurrences, [])
  assert.deepEqual(removed.excluded, ['w1', 'w2'])
  assert.deepEqual(removed.removed, {})
})
