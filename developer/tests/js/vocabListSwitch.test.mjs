import assert from 'node:assert/strict'
import { register } from 'node:module'
import { test } from 'node:test'
import { createVocabularyListSwitch } from '../../../apps/writing-vue/src/modules/vocabulary/vocabListSwitch.js'

// Resolve the production module's Vite alias when running it directly in Node.
const src = new URL('../../../apps/writing-vue/src/', import.meta.url)
register('data:text/javascript,' + encodeURIComponent(`
  export function resolve(specifier, context, nextResolve) {
    const resolved = specifier.startsWith('@/')
      ? new URL(specifier.slice(2), ${JSON.stringify(src.href)}).href
      : specifier
    return nextResolve(resolved, context)
  }
`))
const { bookVocabulary, dataListId, loadStudyVocabulary, withListContent } = await import(new URL('modules/vocabulary/vocabStudyLists.js', src))

test('books and units reuse personal rows in member order without another row query', async () => {
  const original = globalThis.window
  const calls = []
  const invoke = async (command, args = {}) => {
    calls.push([command, args.unitId])
    if (command === 'vocab_books') return [{ id: 'book', title: 'Book' }]
    if (command === 'vocab_book_units') return [{ id: 'unit', title: 'Unit' }]
    if (command === 'vocab_book_member_ids') return args.unitId ? ['a'] : ['b', 'a']
    throw new Error('Unexpected row query ' + command)
  }
  globalThis.window = { __TAURI_INTERNALS__: { invoke }, __TAURI__: { core: { invoke } } }
  try {
    const rows = [{ id: 'a', review: { lapses: 2 } }, { id: 'b' }, { id: 'other' }]
    const book = await loadStudyVocabulary('book:book', rows)
    const unit = await loadStudyVocabulary('book:book/unit:unit', rows)
    assert.deepEqual(book.items, [rows[1], rows[0]])
    assert.equal(book.items[1], unit.items[0])
    assert.equal(unit.items[0], rows[0])
    assert.deepEqual(calls.filter(([name]) => name === 'vocab_book_member_ids'),
      [['vocab_book_member_ids', null], ['vocab_book_member_ids', 'unit']])
    assert.throws(() => bookVocabulary(['a', 'missing'], rows), /membership changed/)
  } finally {
    if (original === undefined) delete globalThis.window
    else globalThis.window = original
  }
})

test('the latest list wins even when a previous durable switch is still pending', async () => {
  const activations = []
  let persisted = 'default'
  let release
  const gate = new Promise(resolve => { release = resolve })
  let started
  const firstStarted = new Promise(resolve => { started = resolve })
  const select = createVocabularyListSwitch(async listId => ({ listId }), async listId => {
    activations.push(listId)
    if (listId === 'p1') {
      started()
      await gate
    }
    persisted = listId
  })
  const first = select('p1')
  await firstStarted
  const latest = select('p4')
  release()
  assert.deepEqual((await Promise.all([first, latest])).map(result => result.listId), ['p1', 'p4'])
  assert.deepEqual(activations, ['p1', 'p4'])
  assert.equal(persisted, 'p4')
})

test('an unknown or failed target leaves the durable choice intact and the queue usable', async () => {
  let persisted = 'custom'
  const select = createVocabularyListSwitch(async id => ({ listId: id === 'unknown' ? 'default' : id }), async id => {
    if (id === 'unavailable') throw new Error('write failed')
    persisted = id
  })
  assert.equal(await select('unknown'), null)
  await assert.rejects(select('unavailable'), /write failed/)
  assert.equal(persisted, 'custom')
  assert.equal((await select('default')).listId, 'default')
  assert.equal(persisted, 'default')
})

test('every list shows the one review a word has', () => {
  const review = { lapses: 3 }
  const items = [{ id: 'shared', review }, { id: 'new', review: null }]
  const content = [{ key: 'reading-highlights', value: { shared: { definition: 'edited' } } }]
  const shown = withListContent(items, 'reading-highlights', content)
  assert.deepEqual(shown.map(item => item.review), [review, null])
  assert.equal(shown[0].definition, 'edited')
  assert.equal(withListContent(items, 'default', content)[0].definition, undefined)
})

test('the quick filters select words across lists and keep notes and edits with their base list', async () => {
  const items = [
    { id: 'a', tags: ['listening-spelling-p4'] }, { id: 'b', tags: ['reading'] },
    { id: 'c', tags: [], dictated: true }, { id: 'd', tags: ['ielts-core'] }
  ]
  const ids = async listId => (await loadStudyVocabulary(listId, items)).items.map(item => item.id)
  assert.deepEqual(await ids('view:listening'), ['a'])
  assert.deepEqual(await ids('view:reading'), ['b'])
  assert.deepEqual(await ids('view:dictated'), ['c'])
  assert.equal((await loadStudyVocabulary('view:reading', items)).listId, 'view:reading')
  assert.deepEqual(['view:listening', 'view:reading', 'view:dictated', 'default'].map(dataListId),
    ['spelling-errors-master', 'reading-highlights', 'all', 'default'])
  const content = [{ key: 'reading-highlights', value: { b: { definition: 'edited' } } }]
  assert.equal(withListContent(items, 'view:reading', content)[1].definition, 'edited')
})

test('a scoped phonetic clear prevails over an older reading note', () => {
  const listId = 'reading-highlights'
  const notes = { [listId]: { inherited: '音标：ɑː；来源：文章', cleared: '音标：ɑː', edited: '音标：ɑː' } }
  const items = [{ id: 'inherited', phonetic: null }, { id: 'cleared', phonetic: 'ɑː' }, { id: 'edited' }]
  const content = [{ key: listId, value: { inherited: { example: 'note fallback' }, cleared: { phonetic: null }, edited: { phonetic: 'ə' } } }]
  const selected = withListContent(items, listId, content, notes)
  assert.deepEqual(selected.map(item => item.phonetic), ['ɑː', null, 'ə'])
})
