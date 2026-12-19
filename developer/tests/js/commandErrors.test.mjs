import assert from 'node:assert/strict'
import { register } from 'node:module'
import { test } from 'node:test'

const src = new URL('../../../apps/writing-vue/src/', import.meta.url)
register('data:text/javascript,' + encodeURIComponent(`
  export function resolve(specifier, context, nextResolve) {
    return nextResolve(specifier.startsWith('@/') ? new URL(specifier.slice(2), ${JSON.stringify(src.href)}).href : specifier, context)
  }
`))
const { unwrapCommandResponse } = await import(new URL('api/tauri-bridge.js', src))
const { listBooks, initializeCoreVocabulary, mergeVocabularyWordList } = await import(new URL('api/vocabulary-books.js', src))
const { expressions } = await import(new URL('api/expressions.js', src))
const { onlineReadingSuite } = await import(new URL('api/online-reading-suite.js', src))

function runtime(t, invoke) {
  const previous = globalThis.window
  const second = t.mock.fn()
  globalThis.window = { __TAURI_INTERNALS__: { invoke }, __TAURI__: { core: { invoke: second } } }
  t.after(() => {
    if (previous === undefined) delete globalThis.window
    else globalThis.window = previous
    assert.equal(second.mock.callCount(), 0, 'a rejection must not dispatch another IPC request')
  })
}

test('adapters accept raw and wrapped data and restrict bare null to unit commands', async t => {
  const replies = [[], { ok: true, data: ['word'] }, null, null, null]
  runtime(t, async () => replies.shift())
  assert.deepEqual(await expressions(), [])
  assert.deepEqual(await listBooks(), ['word'])
  assert.equal(await initializeCoreVocabulary(), null)
  assert.equal(await onlineReadingSuite.save('suite', '1', null, 42), null)
  await assert.rejects(listBooks(), { code: 'tauri.empty' })
  for (const value of [false, 0, '', { ok: 'unknown' }, { ok: true, count: 1 }]) {
    assert.equal(unwrapCommandResponse(value), value)
  }
})

test('a raw Result rejection and a returned CommandResponse preserve identical recovery advice', async t => {
  let payload
  runtime(t, async command => {
    if (command === 'vocab_merge_wordlist') throw payload
    assert.equal(command, 'vocab_expressions')
    return { ok: false, error: payload }
  })
  for (const kind of ['temporary', 'conflict', 'invalid_input', 'outcome_unknown']) {
    const context = Object.freeze({ errorKind: kind, runId: 'run', revision: 7 })
    for (const [code, invoke] of [
      ['vocab.error', () => mergeVocabularyWordList('list', [])],
      ['enrichment.error', () => expressions()]
    ]) {
      payload = { code, message: 'native detail', retryable: kind === 'temporary', context, causeId: 'trace' }
      await assert.rejects(invoke(), error => {
        assert.equal(error.code, code)
        assert.equal(error.kind, kind)
        assert.equal(error.retryable, kind === 'temporary')
        assert.equal(error.rawMessage, 'native detail')
        assert.equal(error.causeId, 'trace')
        assert.deepEqual(error.context, context)
        return true
      })
    }
  }
})

test('nested legacy rejections, strings and lost write replies retain details with a single dispatch', async t => {
  const failures = [
    { error: { code: 'vocab.error', message: 'busy', retryable: true, cause_id: 'trace', context: { id: 1 } } },
    'legacy text',
    new TypeError('lost reply'),
    { code: 'lan.unreachable', retryable: true, message: 'network' }
  ]
  let count = 0
  runtime(t, async () => { throw failures[count++] })
  const save = () => mergeVocabularyWordList('list', [])
  await assert.rejects(save(), { code: 'vocab.error', kind: 'temporary', retryable: true, causeId: 'trace', context: { id: 1 } })
  await assert.rejects(save(), { code: 'tauri.string', rawMessage: 'legacy text', retryable: false })
  await assert.rejects(save(), { kind: 'outcome_unknown', rawMessage: 'lost reply', retryable: false })
  await assert.rejects(save(), { kind: 'outcome_unknown', code: 'lan.unreachable', retryable: false })
  assert.equal(count, failures.length)
})

test('the legacy global transport still works in isolation and rejects mock envelopes', async t => {
  runtime(t, null)
  globalThis.window.__TAURI__.core.invoke = async () => ({
    ok: false, error: { code: 'vocab.dictation_invalid_answer', message: 'correct this', retryable: false }
  })
  await assert.rejects(initializeCoreVocabulary(), { code: 'vocab.dictation_invalid_answer', kind: 'invalid_input' })
})
