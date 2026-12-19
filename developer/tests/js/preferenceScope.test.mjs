import assert from 'node:assert/strict'
import { register } from 'node:module'
import { test } from 'node:test'

const src = new URL('../../../apps/writing-vue/src/', import.meta.url)
register('data:text/javascript,' + encodeURIComponent(`
  export function resolve(specifier, context, nextResolve) {
    return nextResolve(specifier.startsWith('@/') ? new URL(specifier.slice(2), ${JSON.stringify(src.href)}).href : specifier, context)
  }
`))
const { initializeAppearance, restoreAppearancePreferences, uiTheme } = await import(new URL('composables/appearance.js', src))
const {
  readPreferenceSnapshot, readPreferenceStrict, reloadTauriPreferences
} = await import(new URL('composables/useTauriPreferences.js', src))
const {
  VOCAB_CUSTOM_LISTS_KEY, loadCustomVocabLists, loadStudyVocabulary, updateCustomVocabLists
} = await import(new URL('modules/vocabulary/vocabStudyLists.js', src))
const { readVocabNotes, saveVocabNote, VOCAB_NOTES_KEY } = await import(new URL('modules/vocabulary/vocabNotes.js', src))
const { DICTATION_SETTINGS_KEY, useDictationSettings } = await import(new URL('modules/vocabulary/dictation/dictationSettings.js', src))

function fixture(t) {
  const store = new Map()
  const reads = []
  const writes = []
  const original = globalThis.window
  const invoke = async (command, { cmd, namespace, keys }) => {
    if (command === 'upsert_setting') {
      writes.push(cmd.key)
      store.set(cmd.key, structuredClone(cmd.value))
      return { ok: true, data: cmd }
    }
    assert.equal(command, 'list_settings')
    assert.equal(namespace, 'frontend-preferences')
    assert.ok(Array.isArray(keys), 'a scoped read must never request the whole namespace')
    const rows = keys.filter(key => store.has(key)).map(key => ({ namespace, key, value: store.get(key) }))
    const body = JSON.stringify({ ok: true, data: rows })
    reads.push({ keys, bytes: Buffer.byteLength(body) })
    return JSON.parse(body)
  }
  globalThis.window = { __TAURI_INTERNALS__: { invoke } }
  t.after(() => {
    if (original === undefined) delete globalThis.window
    else globalThis.window = original
  })
  return { store, reads, writes, invoke }
}

test('before mount, appearance requests and parses exactly the same small response with large vocabulary data', async t => {
  const { store, reads } = fixture(t)
  store.set('ui-appearance', { theme: 'dark', locale: 'zh-CN' })
  for (const size of [0, 1_000_000]) {
    store.set(VOCAB_NOTES_KEY, { all: { n: 'n'.repeat(size) } })
    store.set('vocabulary-dictation-session', { history: ['a'.repeat(size)] })
    const started = performance.now()
    await initializeAppearance()
    assert.equal(uiTheme.value, 'dark')
    t.diagnostic(JSON.stringify({ size, ipcBytes: reads.at(-1).bytes, appearanceMs: performance.now() - started }))
  }
  assert.deepEqual(reads.map(read => read.keys), [['ui-appearance'], ['ui-appearance']])
  assert.equal(reads[0].bytes, reads[1].bytes)
  assert.ok(reads[1].bytes < 256)
  assert.equal((await readPreferenceStrict(VOCAB_NOTES_KEY, {})).all.n.length, 1_000_000)
  assert.equal(reads.length, 3)
})

test('the list and notes use one snapshot and re-read only their own keys before merging', async t => {
  const { store, reads, writes } = fixture(t)
  const list = { id: 'list:one', title: 'one', members: ['a'] }
  store.set(VOCAB_CUSTOM_LISTS_KEY, [list])
  store.set(VOCAB_NOTES_KEY, { all: { a: 'old' } })
  const snapshot = await readPreferenceSnapshot([VOCAB_CUSTOM_LISTS_KEY, VOCAB_NOTES_KEY])
  const lists = await loadCustomVocabLists(snapshot)
  assert.deepEqual((await loadStudyVocabulary(list.id, [{ id: 'a' }], lists)).items, [{ id: 'a' }])
  assert.equal((await readVocabNotes(snapshot)).all.a, 'old')
  assert.equal(reads.length, 1)
  store.set(VOCAB_CUSTOM_LISTS_KEY, [list, { ...list, id: 'list:synced' }])
  store.set(VOCAB_NOTES_KEY, { all: { a: 'synced' } })
  await updateCustomVocabLists(current => [...current, { ...list, id: 'list:two' }])
  await saveVocabNote('all', 'b', 'mine')
  assert.deepEqual(store.get(VOCAB_NOTES_KEY).all, { a: 'synced', b: 'mine' })
  assert.equal(store.get(VOCAB_CUSTOM_LISTS_KEY)[1].id, 'list:synced')
  assert.deepEqual(reads.slice(1).map(read => read.keys), [[VOCAB_CUSTOM_LISTS_KEY], [VOCAB_NOTES_KEY]])
  store.set(VOCAB_NOTES_KEY, { all: null })
  await assert.rejects(saveVocabNote('all', 'b', 'x'), /unreadable/)
  assert.deepEqual(writes, [VOCAB_CUSTOM_LISTS_KEY, VOCAB_NOTES_KEY])
})

test('a restore discards pending and cached values even if reloading appearance fails', async t => {
  const { store, invoke } = fixture(t)
  store.set('saved', 1)
  await readPreferenceStrict('saved', null)
  let release
  let start
  const started = new Promise(resolve => { start = resolve })
  window.__TAURI_INTERNALS__.invoke = async (command, args) => {
    if (args.keys.includes('late')) {
      start()
      return new Promise(resolve => { release = resolve })
    }
    throw new Error('read unavailable')
  }
  const late = readPreferenceStrict('late', null)
  await started
  let notified = false
  await assert.rejects(restoreAppearancePreferences(async () => {
    store.set('saved', 2)
    store.set('late', 3)
  }, () => { notified = true }))
  assert.equal(notified, true)
  release({ ok: true, data: [{ key: 'late', value: 0 }] })
  await assert.rejects(late, /changed/)
  window.__TAURI_INTERNALS__.invoke = invoke
  assert.equal(await readPreferenceStrict('saved', null), 2)
  assert.equal(await readPreferenceStrict('late', null), 3)
})

test('dictation does not save over a restore when its fresh read failed', async t => {
  const { store, writes, invoke } = fixture(t)
  store.set(DICTATION_SETTINGS_KEY, { batchSize: 10 })
  const dictation = useDictationSettings()
  await dictation.ready
  assert.equal(dictation.settings.value.batchSize, 10)
  store.set(DICTATION_SETTINGS_KEY, { batchSize: 50 })
  window.__TAURI_INTERNALS__.invoke = async () => { throw new Error('read unavailable') }
  await reloadTauriPreferences()
  await assert.rejects(dictation.update({ shuffle: false }), /not saved/)
  assert.deepEqual(writes, [])
  window.__TAURI_INTERNALS__.invoke = invoke
  await dictation.update({ shuffle: false })
  assert.equal(store.get(DICTATION_SETTINGS_KEY).batchSize, 50)
})
