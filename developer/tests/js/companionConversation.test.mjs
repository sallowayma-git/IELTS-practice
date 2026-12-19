import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { createRequire } from 'node:module'
import test from 'node:test'
import * as stream from '../../../apps/writing-vue/src/modules/companion/stream.js'

// Use the real Vue refs and stream reducer with a controllable IPC channel.
function conversation() {
  const app = createRequire(new URL('../../../apps/writing-vue/package.json', import.meta.url))
  const ts = app('typescript')
  const source = new URL('../../../apps/writing-vue/src/modules/companion/composables/useCompanionConversation.js', import.meta.url)
  const code = ts.transpileModule(readFileSync(source, 'utf8'), {
    compilerOptions: { module: ts.ModuleKind.CommonJS, target: ts.ScriptTarget.ES2022 }
  }).outputText
  const turns = []
  let sequence = 0
  const modules = {
    vue: app('vue'),
    '../stream.js': stream,
    '@/i18n/index.js': { formatUiError: String },
    '@/api/companion-client.js': {
      newClientRequestId: () => String(++sequence),
      send: (request, notify) => new Promise(resolve => {
        turns.push({ request, notify, finish: id => resolve({
          thread: { id },
          userMessage: { id: id + '-q', role: 'user', sequence: 1, content: request.content },
          assistantMessage: { id: id + '-a', role: 'assistant', sequence: 2, content: 'reply' }
        }) })
      })
    }
  }
  const api = {}
  new Function('require', 'exports', code)(name => modules[name], api)
  return { ui: api.useCompanionConversation(), turns }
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
