import assert from 'node:assert/strict'
import { register } from 'node:module'
import { test } from 'node:test'

// Stand in for the SQLite settings store and resolve the production Vite alias.
const store = new Map()
globalThis.__settingsStore = store
const stub = 'data:text/javascript,' + encodeURIComponent(`
  const store = globalThis.__settingsStore
  export async function listSettings() { return { items: [...store].map(([key, value]) => ({ key, value })) } }
  export async function upsertSetting(scope, key, value) { await new Promise(r => setTimeout(r, key === 'slow' ? 5 : 0)); store.set(key, structuredClone(value)) }
`)
const src = new URL('../../../apps/writing-vue/src/', import.meta.url)
register('data:text/javascript,' + encodeURIComponent(`
  export function resolve(specifier, context, nextResolve) {
    if (specifier === '@/api/settings-repository.js') return { url: ${JSON.stringify(stub)}, shortCircuit: true }
    return nextResolve(specifier.startsWith('@/') ? new URL(specifier.slice(2), ${JSON.stringify(src.href)}).href : specifier, context)
  }
`))
const { updateCustomVocabLists, loadCustomVocabLists } = await import(new URL('modules/vocabulary/vocabStudyLists.js', src))
const { changeDictationFavorite, DICTATION_FAVORITES_ID } = await import(new URL('modules/vocabulary/vocabDictationCore.js', src))
const { startDeviceSyncRefresh } = await import(new URL('composables/useDeviceSyncRefresh.js', src))

const KEY = 'vocabulary-custom-lists'
const list = (id, members = []) => ({ id: `list:${id}`, title: id, members })
const sleep = ms => new Promise(resolve => setTimeout(resolve, ms))

test('a list that arrived after load survives every kind of write', async () => {
  store.set(KEY, [list('mine', ['a'])])
  const loadedByPage = await loadCustomVocabLists()
  store.set(KEY, [...loadedByPage, list('synced', ['x'])])

  await updateCustomVocabLists(lists => changeDictationFavorite(lists, 'w1', true))
  await updateCustomVocabLists(lists => lists.map(entry => entry.id === 'list:mine' ? { ...entry, members: [...entry.members, 'b'] } : entry))
  await updateCustomVocabLists(lists => [...lists, list('created')])
  const stored = (await loadCustomVocabLists()).map(entry => entry.id)
  assert.deepEqual(stored.sort(), ['list:created', 'list:dictation-favorites', 'list:mine', 'list:synced'].sort())
  assert.deepEqual((await loadCustomVocabLists()).find(entry => entry.id === 'list:mine').members, ['a', 'b'])
  assert.equal(DICTATION_FAVORITES_ID, 'list:dictation-favorites')
})

test('concurrent writes do not lose each other and an unchanged result skips the write', async () => {
  store.set(KEY, [])
  await Promise.all(['a', 'b', 'c', 'd'].map(id => updateCustomVocabLists(lists => [...lists, list(id)])))
  assert.deepEqual((await loadCustomVocabLists()).map(entry => entry.id), ['list:a', 'list:b', 'list:c', 'list:d'])
  const before = store.get(KEY)
  await updateCustomVocabLists(lists => lists)
  assert.equal(store.get(KEY), before)
})

test('a stored value that cannot be read is never overwritten, and the queue stays usable', async () => {
  store.set(KEY, 'garbage')
  await assert.rejects(updateCustomVocabLists(lists => [...lists, list('x')]), /unreadable/)
  assert.equal(store.get(KEY), 'garbage')
  store.set(KEY, [])
  await updateCustomVocabLists(lists => [...lists, list('y')])
  assert.equal((await loadCustomVocabLists()).length, 1)
})

function harness(options = {}) {
  let emit
  let unsubscribed = 0
  let reloads = 0
  const subscribe = async (event, handler) => {
    assert.equal(event, 'device-sync-applied')
    emit = handler
    return () => { unsubscribed++ }
  }
  const stop = startDeviceSyncRefresh(() => { reloads++ }, { subscribe, enabled: () => true, debounceMs: 20, retryMs: 10, ...options })
  return { fire: () => emit(), stop, reloads: () => reloads, unsubscribed: () => unsubscribed }
}

test('a burst of sync events reloads once', async () => {
  const h = harness()
  await sleep(5)
  h.fire(); h.fire(); h.fire()
  await sleep(60)
  assert.equal(h.reloads(), 1)
  h.stop()
})

test('a reload waits while the learner is busy and runs once they are done', async () => {
  let busy = true
  const h = harness({ busy: () => busy })
  await sleep(5)
  h.fire()
  await sleep(80)
  assert.equal(h.reloads(), 0)
  busy = false
  await sleep(40)
  assert.equal(h.reloads(), 1)
  h.stop()
})

test('without defer a busy event is dropped, and a disabled environment never subscribes', async () => {
  const h = harness({ busy: () => true, defer: false })
  await sleep(5)
  h.fire()
  await sleep(60)
  assert.equal(h.reloads(), 0)
  h.stop()
  let subscribed = false
  startDeviceSyncRefresh(() => {}, { enabled: () => false, subscribe: async () => { subscribed = true } })()
  await sleep(5)
  assert.equal(subscribed, false)
})

test('stopping unsubscribes and cancels a pending reload', async () => {
  const h = harness()
  await sleep(5)
  h.fire()
  h.stop()
  await sleep(60)
  assert.equal(h.reloads(), 0)
  assert.equal(h.unsubscribed(), 1)
})
