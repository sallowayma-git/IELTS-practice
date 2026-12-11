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
const { withStudyReviews } = await import(new URL('modules/vocabulary/vocabStudyLists.js', src))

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

test('a named list displays its own review state for a shared word', async () => {
  const listId = 'reading-highlights'
  const scoped = { lapses: 3 }
  const items = [{ id: 'shared', review: { lapses: 0 } }, { id: 'new', review: { lapses: 1 } }]
  const reviews = [
    { listId, itemId: 'shared', review: scoped },
    { listId: 'default', itemId: 'shared', review: { lapses: 2 } }
  ]

  assert.deepEqual(withStudyReviews(items, listId, reviews).map(item => item.review), [scoped, null])
})

test('a scoped phonetic clear prevails over an older reading note', () => {
  const listId = 'reading-highlights'
  const notes = { [listId]: { inherited: '音标：ɑː；来源：文章', cleared: '音标：ɑː', edited: '音标：ɑː' } }
  const items = [{ id: 'inherited', phonetic: null }, { id: 'cleared', phonetic: 'ɑː' }, { id: 'edited' }]
  const content = [{ key: listId, value: { inherited: { example: 'note fallback' }, cleared: { phonetic: null }, edited: { phonetic: 'ə' } } }]
  const selected = withStudyReviews(items, listId, [], content, notes)
  assert.deepEqual(selected.map(item => item.phonetic), ['ɑː', null, 'ə'])
})
