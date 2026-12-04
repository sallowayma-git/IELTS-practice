import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { test } from 'node:test'
import { parseVocabularyProgress } from '../../../apps/writing-vue/src/modules/vocabulary/vocabFileIO.js'
import {
  findReadingVocabBackupAsset, hasReadingVocabBackup, mergeReadingVocabBackup, prepareReadingVocabImport, resolveReadingVocabBackup,
  translateReadingVocabBackupAnchor
} from '../../../apps/writing-vue/src/modules/vocabulary/readingVocabBackup.js'

const fixture = name => readFileSync(new URL(`../fixtures/${name}.json`, import.meta.url), 'utf8')
const exported = fixture('vocabulary_legacy_export')

test('a real original AppData export produces the same payload tested via native IPC', () => {
  const normalized = parseVocabularyProgress(exported)
  assert.deepEqual(normalized, JSON.parse(fixture('vocabulary_legacy_restore_payload')))
  assert.equal(normalized.activeListId, 'custom')
  assert.equal(normalized.updateExisting, false)
  assert.deepEqual(normalized.lists.map(list => [list.listId, list.words[0].box, list.words[0].correctCount]), [
    ['default', 2, 3], ['custom', 4, 5]
  ])
})

test('the original reading graph binds an exact bundled passage and keeps the unavailable source', () => {
  const backup = JSON.parse(exported)
  assert.equal(hasReadingVocabBackup(backup), true)
  assert.equal(hasReadingVocabBackup({ envelopes: { 'vocab.words': { data: [] } } }), false)
  const { document, ownerHints } = prepareReadingVocabImport(backup)
  assert.deepEqual(mergeReadingVocabBackup(document, backup), document)
  const id = 'p1-high-01'
  const assets = new Map([[id, { id, sourceKind: 'builtin' }]])
  const localPayload = JSON.parse(readFileSync(new URL(
    '../../../assets/resource-pack/reading/payloads/p1-high-01.json', import.meta.url
  ), 'utf8'))
  const text = localPayload.passage.blocks.map(block => block.html?.replace(/<[^>]*>/gu, '') ?? '').join('\n')
  const projection = resolveReadingVocabBackup(document, {
    resolveAsset: (source, article) => findReadingVocabBackupAsset(assets, source, article),
    resolveItemId: (ref, term) => ref.listId === 'custom' && term === 'embassy' ? 'canonical-embassy' : null,
    resolveAnchor: (_, anchor) => translateReadingVocabBackupAnchor(text, anchor)
  })
  assert.equal(projection.missingArticles, 1)
  assert.equal(projection.unavailable[0].article.title, 'Unavailable fixture article')
  assert.equal(document.reading.articles.length, 2)
  assert.deepEqual(projection.articles.map(article => article.assetId), [id])
  assert.equal(projection.occurrences.length, 1)
  const [{ anchor, itemId }] = projection.occurrences
  assert.equal(itemId, 'canonical-embassy')
  assert.equal(text.slice(anchor.startOffset, anchor.endOffset), 'embassy')
  assert.equal(ownerHints['["term","embassy"]'].definition, 'Custom fixture definition')
})

test('an unavailable article retains its vocabulary independently of canonical IDs and the local catalog', () => {
  const { document } = prepareReadingVocabImport(JSON.parse(exported))
  const projection = resolveReadingVocabBackup(document, {
    resolveAsset: () => null,
    resolveItemId: () => { throw new Error('unavailable sources do not require local vocabulary rows') }
  })
  const source = projection.unavailable.find(row => row.article.title === 'A Brief History of Tea')
  assert.deepEqual([...source.terms.keys()], ['embassy'])
  assert.equal(source.terms.get('embassy').pending, 1)
  assert.equal(source.terms.get('embassy').term.wordRef.listId, 'custom')
})
