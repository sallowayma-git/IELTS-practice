import assert from 'node:assert/strict'
import { test } from 'node:test'
import { createVocabularyListSwitch } from '../../../apps/writing-vue/src/modules/vocabulary/vocabListSwitch.js'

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
