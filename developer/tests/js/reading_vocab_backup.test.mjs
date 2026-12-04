import assert from 'node:assert/strict'
import { test } from 'node:test'
import {
  findReadingVocabBackupAsset, mergeReadingVocabBackup, readingVocabBackupAnchorArea, readingVocabBackupOwnerHints, removeReadingVocabBackupArticle, resolveReadingVocabBackup,
  translateReadingVocabBackupAnchor
} from '../../../apps/writing-vue/src/modules/vocabulary/readingVocabBackup.js'

const first = '2026-01-01T00:00:00.000Z'
const removed = '2026-01-02T00:00:00.000Z'
const latest = '2026-01-03T00:00:00.000Z'
const stamp = { at: removed, revision: 7 }
const id = (...parts) => JSON.stringify(parts)
const source = (kind, libraryId) => ({ id: id('source', kind, libraryId), kind, libraryId })
const term = { id: id('term', 'apple'), normalizedTerm: 'apple', wordRef: { listId: 'default', wordId: 'local-apple' }, createdAt: first }
const builtin = source('builtin', 'main')
const imported = source('imported', 'mine')
const article = source => ({ id: id('article', source.id, 'P1'), sourceId: source.id, examId: 'P1', title: 'Passage', createdAt: first })
const localArticle = article(builtin)
const foreignArticle = article(imported)
const relation = article => ({ id: id('association', article.id, term.id), articleId: article.id, termId: term.id, manual: false, createdAt: first, updatedAt: first })
const localRelation = relation(localArticle)
const foreignRelation = relation(foreignArticle)
const occurrence = relation => ({
  id: id('occurrence', relation.articleId, term.id, 'passage/p1', 'version', 0, 5),
  associationId: relation.id, scopeId: 'passage/p1', contentVersion: 'version',
  quote: 'apple', startOffset: 0, endOffset: 5, createdAt: first, updatedAt: first
})
const localOccurrence = occurrence(localRelation)
const visit = article => ({ id: article.id, articleId: article.id, firstVisitedAt: first, lastVisitedAt: first })
const document = (reading = {}, tombstones = {}) => ({ schemaVersion: 1, generation: 'initial', reading, tombstones })
const old = document({
  sources: [builtin, imported], articles: [localArticle, foreignArticle], terms: [term],
  associations: [localRelation, foreignRelation], occurrences: [localOccurrence, occurrence(foreignRelation)],
  visits: [visit(localArticle), visit(foreignArticle)]
})

test('idempotent scope-specific removal preserves other sources and visits', () => {
  const local = document({}, { occurrences: { [localOccurrence.id]: stamp } })
  const backup = { envelopes: { 'vocab.readingState': { state: 'present', data: old } } }
  const merged = mergeReadingVocabBackup(local, backup)
  assert.deepEqual(merged.reading.occurrences, [occurrence(foreignRelation)])
  assert.deepEqual(merged.reading.associations, [foreignRelation])
  assert.equal(merged.reading.visits.length, 2)
  assert.deepEqual(mergeReadingVocabBackup(merged, backup), merged)
})

test('removing an unavailable source word preserves the other source, owner and visit after reimport', () => {
  const edited = removeReadingVocabBackupArticle(old, foreignArticle.id, { termIds: [term.id], now: new Date(removed) })
  const merged = mergeReadingVocabBackup(edited, old)
  assert.deepEqual(merged.reading.associations, [localRelation])
  assert.deepEqual(merged.reading.occurrences, [localOccurrence])
  assert.deepEqual(merged.reading.terms, [term])
  assert.equal(merged.reading.visits.length, 2)
  const laterMatch = resolveReadingVocabBackup(merged, {
    resolveAsset: source => source.libraryId, resolveItemId: ref => ref.wordId, resolveAnchor: (_, row) => row
  })
  assert.equal(laterMatch.articles.length, 2)
  assert.deepEqual(laterMatch.occurrences.map(row => row.article.assetId), ['main'])
})

test('clearing an unavailable article keeps its visit; removing its card hides it until a newer visit', () => {
  const cleared = removeReadingVocabBackupArticle(old, foreignArticle.id, { now: new Date(removed) })
  const options = { resolveAsset: () => null, resolveItemId: ref => ref.wordId }
  const clearedSource = resolveReadingVocabBackup(mergeReadingVocabBackup(cleared, old), options)
    .unavailable.find(row => row.article.id === foreignArticle.id)
  assert.equal(clearedSource.terms.size, 0)
  assert.equal(clearedSource.visit.lastVisitedAt, first)

  const removedCard = removeReadingVocabBackupArticle(cleared, foreignArticle.id, { removeVisit: true, now: new Date(removed) })
  const merged = mergeReadingVocabBackup(removedCard, old)
  assert.deepEqual(resolveReadingVocabBackup(merged, options).unavailable.map(row => row.article.id), [localArticle.id])
  const revisited = mergeReadingVocabBackup(merged, document({ visits: [{ ...visit(foreignArticle), lastVisitedAt: latest }] }))
  assert.equal(resolveReadingVocabBackup(revisited, options).unavailable.find(row => row.article.id === foreignArticle.id).visit.lastVisitedAt, latest)
})

test('canonical tombstones remove stale terms and leave a later recollection intact', () => {
  const deletion = { canonicalTerms: { [term.id]: stamp }, terms: { [term.id]: stamp } }
  const cleared = mergeReadingVocabBackup(old, document({}, deletion))
  assert.equal(cleared.reading.terms.length, 0)
  assert.equal(cleared.reading.associations.length, 0)
  assert.equal(cleared.reading.visits.length, 2)

  const recollected = {
    ...old.reading, terms: [{ ...term, createdAt: latest }],
    associations: [{ ...localRelation, manual: true, createdAt: latest, updatedAt: latest }], occurrences: []
  }
  const merged = mergeReadingVocabBackup(document(recollected, deletion), old)
  assert.equal(merged.reading.terms[0].createdAt, latest)
  assert.deepEqual(merged.reading.associations, recollected.associations)
})

test('a visit requires an exact article map and an occurrence requires translated offsets', () => {
  const local = document({ ...old.reading, associations: [{ ...localRelation, manual: true }, foreignRelation] })
  const resolveAsset = (source, article) => source.kind === 'builtin' && article.examId === 'P1' ? 'reading-1' : null
  const resolveItemId = ref => ref.wordId
  const resolveAnchor = (assetId, row) => assetId === 'reading-1' && row.scopeId === 'passage/p1'
    ? { scope: 'passage', quote: row.quote, startOffset: 10, endOffset: 15 } : null
  const result = resolveReadingVocabBackup(local, { resolveAsset, resolveItemId, resolveAnchor })
  assert.equal(result.articles.length, 1)
  assert.equal(result.articles[0].visit.lastVisitedAt, first)
  assert.equal(result.manual[0].itemId, term.wordRef.wordId)
  assert.equal(result.occurrences[0].anchor.startOffset, 10)
  assert.deepEqual(resolveReadingVocabBackup(local, { resolveAsset, resolveItemId }).occurrences, [])
})

test('stored original backup wrapper resolves owner metadata and an exact built-in article', () => {
  const backup = { data: { format: 'ielts-atlas-data-v2', envelopes: {
    'vocab.readingState': { state: 'present', data: old },
    'vocab.words': { state: 'present', data: [{ id: 'local-apple', word: 'Apple', meaning: '苹果' }] }
  } } }
  const document = mergeReadingVocabBackup(null, backup)
  const hints = readingVocabBackupOwnerHints(null, backup, document.reading)
  assert.equal(hints[term.id].definition, '苹果')
  const assets = new Map([['P1', { id: 'P1', sourceKind: 'builtin' }]])
  assert.equal(findReadingVocabBackupAsset(assets, builtin, localArticle), null)
  assert.equal(findReadingVocabBackupAsset(assets, { ...builtin, libraryId: 'default' }, localArticle), 'P1')
  assert.equal(findReadingVocabBackupAsset(assets, imported, foreignArticle), null)
  const collision = resolveReadingVocabBackup(document, { resolveAsset: () => 'P1', resolveItemId: ref => ref.wordId })
  assert.equal(collision.articles.length, 0)
  assert.equal(collision.missingArticles, 2)
})

test('only unique exact context can translate an original offset to the rendered region', () => {
  const anchor = { quote: 'apple', before: 'An ', after: ' tree' }
  const rendered = '🍏 Another block. An apple tree. An apple orchard.'
  const translated = translateReadingVocabBackupAnchor(rendered, anchor)
  assert.equal(rendered.slice(translated.startOffset, translated.endOffset), 'apple')
  assert.equal(translated.startOffset, rendered.indexOf('apple'))
  assert.equal(translateReadingVocabBackupAnchor('An apple tree. An apple tree.', anchor), null)
  assert.equal(translateReadingVocabBackupAnchor('An apple orchard.', anchor), null)
  assert.equal(translateReadingVocabBackupAnchor(rendered, { quote: 'orchard' }), null)
})

test('equal article clocks break title ties deterministically without losing content bindings', () => {
  const left = { ...localArticle, title: 'First', titleUpdatedAt: first, contentRefs: ['first'] }
  const right = { ...localArticle, title: 'Second', titleUpdatedAt: first, contentRefs: ['second'] }
  const snapshot = article => document({ sources: [builtin], articles: [article] })
  const merged = mergeReadingVocabBackup(snapshot(left), snapshot(right))
  assert.deepEqual(mergeReadingVocabBackup(snapshot(right), snapshot(left)), merged)
  assert.deepEqual(merged.reading.articles[0].contentRefs, ['first', 'second'])
  assert.equal(merged.reading.articles[0].title, 'Second')
})

test('pre-graph mirrors restore visits, manual membership, owner hints and exact legacy anchors', () => {
  const backup = { data: { format: 'ielts-atlas-data-v2', envelopes: {
    'vocab.readingVocabWords': { state: 'present', data: [{
      word: 'Apple', meaning: '苹果', phonetic: 'ˈæpəl', example: 'An apple tree.', examId: 'p1-high-01',
      examTitle: 'First passage', createdAt: Date.parse(first), highlights: [
        { text: 'apple', scope: 'passage-1', startOffset: 3, endOffset: 8, before: 'An ', after: ' tree' },
        { text: 'apple', startOffset: 3, endOffset: 4 },
        { text: 'pears', startOffset: 3, endOffset: 8 }
      ]
    }] },
    'vocab.readingBookshelfExams': { state: 'present', data: [
      { examId: 'p1-high-01', firstUsedAt: Date.parse(first) - 1000, lastOpenedAt: latest },
      { examId: 'missing', source: { kind: 'imported', id: 'old-library' }, title: 'Missing passage', firstUsedAt: first }
    ] }
  } } }
  const merged = mergeReadingVocabBackup(null, backup)
  assert.deepEqual(mergeReadingVocabBackup(merged, backup), merged)
  assert.equal(merged.reading.articles.length, 2)
  assert.equal(merged.reading.associations[0].manual, true)
  assert.equal(merged.reading.occurrences.length, 1)
  const [anchor] = merged.reading.occurrences
  assert.equal(readingVocabBackupAnchorArea(anchor.scopeId), 'passage')
  assert.equal(translateReadingVocabBackupAnchor('Previous. An apple tree.', anchor)?.startOffset, 13)
  assert.deepEqual(readingVocabBackupOwnerHints(null, backup, merged.reading)[term.id], {
    term: 'Apple', definition: '苹果', phonetic: 'ˈæpəl', example: 'An apple tree.'
  })
  const projection = resolveReadingVocabBackup(merged, {
    resolveAsset: (source, article) => source.kind === 'builtin' ? article.examId : null,
    resolveItemId: (_, term) => term,
    resolveAnchor: (_, anchor) => anchor
  })
  assert.equal(projection.articles[0].visit.lastVisitedAt, latest)
  assert.equal(projection.articles[0].visit.firstVisitedAt, '2025-12-31T23:59:59.000Z')
  assert.equal(projection.missingArticles, 1)
  assert.equal(projection.manual[0].itemId, 'apple')
})

test('native reading state is authoritative and modern deletion fences apply to converted mirrors', () => {
  const mirrors = {
    'vocab.readingVocabWords': { state: 'present', data: [{ word: 'apple', examId: 'P1', createdAt: first, source: { kind: 'builtin', id: 'main' } }] }
  }
  const deleted = document({}, { associations: { [localRelation.id]: stamp } })
  assert.equal(mergeReadingVocabBackup(deleted, { envelopes: mirrors }).reading.associations.length, 0)
  const authoritative = { envelopes: { ...mirrors, 'vocab.readingState': { state: 'cleared' } } }
  assert.equal(mergeReadingVocabBackup(null, authoritative).reading.articles.length, 0)
})

test('source-bearing mirror highlights with the same exam ID keep their separate article identities', () => {
  const backup = { envelopes: { 'vocab.readingVocabWords': { data: [{
    word: 'apple', examId: 'P1', articleId: localArticle.id, createdAt: first,
    highlights: [localArticle, foreignArticle].map(article => ({
      articleId: article.id, examId: 'P1', startOffset: 0, endOffset: 5, quote: 'apple'
    }))
  }] } } }
  const merged = mergeReadingVocabBackup(null, backup)
  assert.deepEqual(new Set(merged.reading.articles.map(row => row.id)), new Set([localArticle.id, foreignArticle.id]))
  assert.equal(merged.reading.associations.length, 2)
  assert.equal(merged.reading.occurrences.length, 2)
  assert.equal(readingVocabBackupAnchorArea('passage-other'), null)
})
