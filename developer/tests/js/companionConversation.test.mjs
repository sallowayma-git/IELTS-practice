import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { createRequire } from 'node:module'
import test from 'node:test'
import * as stream from '../../../apps/writing-vue/src/modules/companion/stream.js'

// Use the real Vue refs and stream reducer with a controllable IPC channel.
function conversation(getThread) {
  const app = createRequire(new URL('../../../apps/writing-vue/package.json', import.meta.url))
  const ts = app('typescript')
  const source = new URL('../../../apps/writing-vue/src/modules/companion/composables/useCompanionConversation.js', import.meta.url)
  const code = ts.transpileModule(readFileSync(source, 'utf8'), {
    compilerOptions: { module: ts.ModuleKind.CommonJS, target: ts.ScriptTarget.ES2022 }
  }).outputText
  const turns = []
  const cancelled = []
  let sequence = 0
  const modules = {
    vue: app('vue'),
    '../stream.js': stream,
    '@/i18n/index.js': { formatUiError: String },
    '@/api/companion-client.js': {
      getThread,
      cancel: async id => { cancelled.push(id) },
      newClientRequestId: () => String(++sequence),
      send: (request, notify) => new Promise((resolve, reject) => {
        turns.push({ request, notify, reject, finish: id => resolve({
          thread: { id },
          userMessage: { id: id + '-q', role: 'user', sequence: 1, content: request.content },
          assistantMessage: { id: id + '-a', role: 'assistant', sequence: 2, content: 'reply' }
        }) })
      })
    }
  }
  const api = {}
  new Function('require', 'exports', code)(name => modules[name], api)
  return { ui: api.useCompanionConversation(), turns, cancelled }
}

const lost = { kind: 'outcome_unknown', code: 'tauri.unknown', retryable: false }
const failed = { code: 'companion.provider_failed', retryable: true }
const threadEvent = id => ({ event: 'thread', data: { thread: { id } } })
function detail(clientRequestId, status, content = 'question') {
  return {
    thread: { id: 'A' }, hasMore: false,
    messages: [
      { id: 'A-q', role: 'user', sequence: 1, content },
      { id: 'A-a', role: 'assistant', sequence: 2, clientRequestId, status, error: status === 'failed' ? failed : undefined }
    ]
  }
}

test('late thread events and text cannot overwrite a different conversation', async () => {
  const { ui, turns } = conversation()
  const first = ui.send('first')
  turns[0].finish('A')
  await first
  ui.startNew()
  const second = ui.send('second')
  assert.equal(turns[1].request.threadId, null)
  turns[1].notify({ event: 'thread', data: { thread: { id: 'B' } } })
  turns[0].notify({ event: 'thread', data: { thread: { id: 'A' } } })
  turns[0].notify({ event: 'delta', data: { text: 'late' } })
  turns[1].notify({ event: 'delta', data: { text: 'current' } })
  assert.equal(ui.thread.value.id, 'B')
  assert.equal(stream.draftText(ui.draft.value), 'current')
  turns[1].finish('B')
  await second
  assert.deepEqual(ui.messages.value.map(message => message.content), ['second', 'reply'])
  const next = ui.send('follow-up')
  assert.equal(turns[2].request.threadId, 'B')
  turns[2].finish('B')
  await next
})

test('readback recognizes a saved reply by request ID even with a later unrelated turn', async () => {
  for (const status of ['completed', 'cancelled']) {
    const { ui, turns } = conversation(async () => {
      const page = detail(turns[0].request.clientRequestId, status)
      page.messages.push({ id: 'later', role: 'user', sequence: 3, content: 'question' })
      return page
    })
    const sent = ui.send('question')
    turns[0].notify(threadEvent('A'))
    turns[0].reject(lost)
    await sent
    assert.equal(ui.orphan.value, null)
    assert.equal(ui.messages.value[1].status, status)
    assert.equal(ui.messages.value.length, 3)
    await ui.retryOrphan()
    assert.equal(turns.length, 1)
  }
})

test('a missing first receipt replays only on request, with frozen references and a fresh channel', async () => {
  const { ui, turns, cancelled } = conversation()
  const references = [{ kind: 'file', label: 'notes', text: 'original' }]
  const sent = ui.send('question', references)
  references[0].text = 'edited'
  turns[0].reject(lost)
  await sent
  assert.equal(turns.length, 1)
  assert.equal(ui.orphan.value.error.retryable, false)
  assert.equal(ui.orphan.value.unconfirmed, true)
  const replay = ui.retryOrphan()
  await ui.retryOrphan()
  assert.equal(turns.length, 2)
  assert.deepEqual(turns[1].request, turns[0].request)
  assert.equal(turns[1].request.threadId, null)
  assert.equal(turns[1].request.references[0].text, 'original')
  turns[1].notify(threadEvent('A'))
  turns[0].notify(threadEvent('B'))
  turns[0].notify({ event: 'delta', data: { text: 'late' } })
  turns[0].notify({ event: 'scheduleEdits', data: { edits: [{ taskId: 'late' }] } })
  turns[1].notify({ event: 'delta', data: { text: 'current' } })
  assert.equal(ui.thread.value.id, 'A')
  assert.equal(stream.draftText(ui.draft.value), 'current')
  assert.deepEqual(ui.draft.value.scheduleEdits, [])
  await ui.stop()
  assert.deepEqual(cancelled, [turns[0].request.clientRequestId])
  turns[1].finish('A')
  await replay
  assert.equal(ui.orphan.value, null)
  assert.deepEqual(ui.messages.value.map(m => m.content), ['question', 'reply'])
})

test('a saved failure can be retried once with a fresh ID, then a missing retry receipt uses that same ID', async () => {
  for (const legacy of [false, true]) {
    let page
    const { ui, turns } = conversation(async () => {
      if (!page) throw new Error('readback unavailable')
      return page
    })
    if (legacy) {
      page = detail(undefined, 'failed')
      await ui.open('A')
    } else {
      const sent = ui.send('question')
      page = detail(turns[0].request.clientRequestId, 'failed')
      turns[0].notify(threadEvent('A'))
      turns[0].reject(failed)
      await sent
    }
    assert.equal(ui.orphan.value, null)
    const user = ui.messages.value[0]
    const previous = ui.messages.value[1].clientRequestId
    const retry = ui.retry(user)
    const attempt = turns.at(-1)
    assert.notEqual(attempt.request.clientRequestId, previous)
    assert.equal(attempt.request.threadId, 'A')
    assert.equal(attempt.request.retryUserMessageId, user.id)
    if (legacy) page = null
    attempt.reject(lost)
    await retry
    assert.equal(ui.orphan.value.unconfirmed, true)
    assert.equal(ui.messages.value.length, 1)
    const replay = ui.retryOrphan()
    assert.notEqual(turns.at(-1), attempt)
    assert.deepEqual(turns.at(-1).request, attempt.request)
    turns.at(-1).finish('A')
    await replay
    assert.deepEqual(ui.messages.value.map(m => m.content), ['question', 'reply'])
  }
})

test('an old answer with the same text or a streaming user row is not a receipt', async () => {
  for (const status of ['completed', 'failed', 'streaming']) {
    const page = detail(undefined, status)
    if (status === 'streaming') page.messages.pop()
    const { ui, turns } = conversation(async () => page)
    const sent = ui.send('question')
    turns[0].notify(threadEvent('A'))
    turns[0].reject({ code: 'tauri.empty' })
    await sent
    assert.equal(ui.orphan.value.unconfirmed, true)
    const replay = ui.retryOrphan()
    assert.deepEqual(turns[1].request, turns[0].request)
    assert.equal(turns[1].request.retryUserMessageId, undefined)
    turns[1].finish('A')
    await replay
    assert.equal(ui.messages.value.length, 2)
  }
})

test('definitive refusals stay non-retryable and an A to B to A switch retires earlier callbacks', async () => {
  const { ui, turns } = conversation(async id => ({ thread: { id }, messages: [], hasMore: false }))
  await ui.open('A')
  const refused = ui.send('question')
  turns[0].reject({ code: 'companion.invalid_request', retryable: false })
  await refused
  await ui.retryOrphan()
  assert.equal(turns.length, 1)
  await ui.open('B')
  await ui.open('A')
  const current = ui.send('new')
  turns[0].notify({ event: 'title', data: { threadId: 'A', title: 'stale' } })
  turns[0].notify({ event: 'delta', data: { text: 'late' } })
  assert.equal(ui.thread.value.title, undefined)
  assert.equal(stream.draftText(ui.draft.value), '')
  turns[1].finish('A')
  await current
})
