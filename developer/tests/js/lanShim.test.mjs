import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { test } from 'node:test'
import vm from 'node:vm'

// The production shim, run in a sandbox with a fake browser around it.
const source = readFileSync(new URL('../../../src-tauri/src/lan/web/shim.js', import.meta.url), 'utf8')

class FakeEventSource {
  static last = null
  constructor(url) { this.url = url; this.readyState = 0; this.closed = false; FakeEventSource.last = this }
  close() { this.closed = true; this.readyState = 2 }
  push(data, id) { this.onmessage({ data: JSON.stringify(data), lastEventId: id === undefined ? '' : String(id) }) }
}

function makeNode() {
  const node = {
    style: {}, children: [], attrs: {}, listeners: {}, parentNode: null, textContent: '',
    appendChild(child) { child.parentNode = node; node.children.push(child); return child },
    removeChild(child) { node.children = node.children.filter(c => c !== child); child.parentNode = null },
    setAttribute(name, value) { node.attrs[name] = value },
    addEventListener(type, fn) { node.listeners[type] = fn }
  }
  return node
}

let seed = 0
const textOf = (node) => node.textContent + node.children.map(textOf).join('')

function boot({ fetchImpl, withUUID = false, existingInternals = false, language = 'zh-CN' } = {}) {
  FakeEventSource.last = null
  const body = makeNode()
  const sandbox = {
    navigator: { language },
    document: { body, createElement: makeNode, addEventListener() {} },
    EventSource: FakeEventSource,
    AbortController,
    TypeError,
    JSON, Promise, Map, Uint8Array, Uint32Array, encodeURIComponent, Date, Number, Math, Object, setTimeout, clearTimeout,
    setInterval: () => 0,
    fetch: (...args) => fetchImpl(...args),
    location: { assign(url) { sandbox.assigned = url } }
  }
  const crypto = { getRandomValues(array) { seed += 1; array.forEach((_, i) => { array[i] = (i * 37 + 11 + seed * 101) % 4294967296 }); return array } }
  if (withUUID) crypto.randomUUID = () => 'native'
  const window = sandbox.window = { crypto, location: sandbox.location }
  if (existingInternals) window.__TAURI_INTERNALS__ = { marker: true }
  vm.runInNewContext(source, sandbox)
  return { window, body, sandbox }
}

const reply = (payload, status = 200) => Promise.resolve({
  ok: status >= 200 && status < 300,
  status,
  text: () => Promise.resolve(typeof payload === 'string' ? payload : JSON.stringify(payload))
})

test('does nothing inside real Tauri', () => {
  const { window } = boot({ existingInternals: true, fetchImpl: () => assert.fail('no fetch') })
  assert.deepEqual({ ...window.__TAURI_INTERNALS__ }, { marker: true })
  assert.equal(window.__LAN_MODE__, undefined)
  assert.equal(FakeEventSource.last, null)
})

test('installs the LAN runtime without exposing window.__TAURI__', () => {
  const { window } = boot({ fetchImpl: () => reply({ ok: true, value: null }) })
  assert.equal(window.__LAN_MODE__, true)
  assert.equal(window.isTauri, true)
  // LAN exposes the same single transport as the packaged runtime.
  assert.equal(window.__TAURI__, undefined)
  const internals = window.__TAURI_INTERNALS__
  assert.equal(internals.metadata.currentWindow.label, 'main')
  assert.equal(internals.metadata.currentWebview.label, 'main')
  assert.equal(internals.convertFileSrc('listening/a b.mp3', 'ielts-audio'), '/__lan/audio/listening%2Fa%20b.mp3')
  assert.equal(FakeEventSource.last.url, '/__lan/events')
})

test('invoke posts once and resolves the raw value, tolerating keep-alive whitespace', async () => {
  const calls = []
  const { window } = boot({
    fetchImpl: (url, init) => { calls.push({ url, init }); return reply('  \n \n{"ok":true,"value":{"a":1}}') }
  })
  assert.deepEqual({ ...await window.__TAURI_INTERNALS__.invoke('get_app_info', { id: 7 }) }, { a: 1 })
  assert.equal(calls.length, 1)
  assert.equal(calls[0].url, '/__lan/invoke')
  assert.equal(calls[0].init.method, 'POST')
  assert.deepEqual(JSON.parse(calls[0].init.body), { cmd: 'get_app_info', args: { id: 7 } })
})

test('a rejection is the raw error value and is never retried', async () => {
  const error = { code: 'lan.forbidden', message: '该功能请在电脑端使用', retryable: false }
  let calls = 0
  const { window } = boot({ fetchImpl: () => { calls += 1; return reply({ ok: false, error }) } })
  await assert.rejects(window.__TAURI_INTERNALS__.invoke('open_author_profile'), (caught) => caught.code === 'lan.forbidden')
  assert.equal(calls, 1)
})

test('channels travel as __CHANNEL__ ids and stream messages reach the callback in the Channel shape', async () => {
  let resolve
  const bodies = []
  const { window } = boot({ fetchImpl: (url, init) => { bodies.push(init.body); return new Promise(done => { resolve = done }) } })
  const internals = window.__TAURI_INTERNALS__
  const received = []
  const id = internals.transformCallback((message) => received.push(message))
  const channel = { toJSON: () => `__CHANNEL__:${id}` }
  const pending = internals.invoke('ota_check', { onEvent: channel })
  assert.deepEqual(JSON.parse(bodies[0]).args, { onEvent: `__CHANNEL__:${id}` })

  FakeEventSource.last.push({ type: 'channel', id, index: 0, message: { delta: 'hi' } })
  resolve({ ok: true, status: 200, text: () => Promise.resolve('{"ok":true,"value":null}') })
  await pending
  // The stream continues after the invoke resolved.
  FakeEventSource.last.push({ type: 'channel', id, index: 1, message: { delta: '!' } })
  assert.deepEqual(received.map(m => ({ ...m })), [{ index: 0, message: { delta: 'hi' } }, { index: 1, message: { delta: '!' } }])
})

test('event plugin listen and unlisten are handled locally', async () => {
  const { window } = boot({ fetchImpl: () => assert.fail('plugin calls never reach the host') })
  const internals = window.__TAURI_INTERNALS__
  const seen = []
  const handler = internals.transformCallback((event) => seen.push(event))
  const eventId = await internals.invoke('plugin:event|listen', { event: 'daily-journal-updated', target: { kind: 'Any' }, handler })
  assert.equal(typeof eventId, 'number')

  FakeEventSource.last.push({ type: 'event', event: 'daily-journal-updated', payload: { day: '2026-12-14' } })
  FakeEventSource.last.push({ type: 'event', event: 'weekly-journal-updated', payload: null })
  assert.equal(seen.length, 1)
  assert.equal(seen[0].event, 'daily-journal-updated')
  assert.equal(seen[0].id, eventId)
  assert.equal(seen[0].payload.day, '2026-12-14')

  window.__TAURI_EVENT_PLUGIN_INTERNALS__.unregisterListener('daily-journal-updated', eventId)
  FakeEventSource.last.push({ type: 'event', event: 'daily-journal-updated', payload: {} })
  assert.equal(seen.length, 1)
})

test('other plugin calls reject cleanly', async () => {
  const { window } = boot({ fetchImpl: () => assert.fail('no fetch') })
  await assert.rejects(window.__TAURI_INTERNALS__.invoke('plugin:dialog|open', {}), (caught) => caught.code === 'lan.forbidden')
})

test('crypto.randomUUID is polyfilled with a v4 id, and left alone when present', () => {
  const fake = boot({ fetchImpl: () => reply({ ok: true, value: null }) })
  const id = fake.window.crypto.randomUUID()
  assert.match(id, /^[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/)
  assert.equal(boot({ withUUID: true, fetchImpl: () => reply({}) }).window.crypto.randomUUID(), 'native')
})

test('a lost session shows one notice and later commands fail without touching the network', async () => {
  let calls = 0
  const { window, body } = boot({ fetchImpl: () => { calls += 1; return reply({ ok: false, error: { code: 'lan.session-lost' } }, 401) } })
  const internals = window.__TAURI_INTERNALS__
  await assert.rejects(internals.invoke('get_app_info'), (caught) => caught.code === 'lan.session-lost')
  await assert.rejects(internals.invoke('ota_check'), (caught) => caught.code === 'lan.session-lost')
  assert.equal(calls, 1)
  assert.equal(body.children.length, 1)
  assert.match(textOf(body.children[0]), /电脑端已收回控制/)

  // A `revoked` event after that adds nothing; the stream is closed.
  FakeEventSource.last.push({ type: 'revoked' })
  assert.equal(body.children.length, 1)
  assert.equal(FakeEventSource.last.closed, true)
})

test('a revoked event alone shows the notice, and its button goes to /pair', () => {
  const { body, sandbox } = boot({ fetchImpl: () => reply({}) })
  FakeEventSource.last.push({ type: 'revoked' })
  const overlay = body.children[0]
  const button = overlay.children[0].children.find(node => node.listeners.click)
  button.listeners.click()
  assert.equal(sandbox.assigned, '/pair')
})

test('a network failure shows a small reconnecting hint that clears on the next success', async () => {
  let fail = true
  const { window, body } = boot({
    fetchImpl: () => fail ? Promise.reject(new TypeError('Failed to fetch')) : reply({ ok: true, value: 1 })
  })
  await assert.rejects(window.__TAURI_INTERNALS__.invoke('get_app_info'), (caught) => caught.code === 'lan.unreachable' && caught.retryable === true)
  assert.equal(body.children.length, 1)
  assert.match(body.children[0].textContent, /正在重新连接/)
  fail = false
  assert.equal(await window.__TAURI_INTERNALS__.invoke('get_app_info'), 1)
  assert.equal(body.children.length, 0)
})

test('missing write acknowledgements require reconciliation and never dispatch twice', async () => {
  for (const [code, response] of [
    ['lan.unreachable', () => Promise.reject(new TypeError('lost reply'))],
    ['lan.bad-response', () => reply('truncated')],
    ['lan.http', () => reply('', 502)]
  ]) {
    let calls = 0
    const { window } = boot({ fetchImpl: () => { calls += 1; return response() } })
    await assert.rejects(window.__TAURI_INTERNALS__.invoke('vocab_merge_wordlist'), error =>
      error.code === code && error.retryable === false && error.context.errorKind === 'outcome_unknown')
    assert.equal(calls, 1)
  }
})

test('English browsers get English copy', async () => {
  const { window, body } = boot({ language: 'en-GB', fetchImpl: () => Promise.reject(new TypeError('x')) })
  await assert.rejects(window.__TAURI_INTERNALS__.invoke('get_app_info'))
  assert.match(body.children[0].textContent, /Reconnecting/)
})

test('two page loads do not share callback ids', () => {
  const a = boot({ fetchImpl: () => reply({}) }).window.__TAURI_INTERNALS__.transformCallback(() => {})
  const b = boot({ fetchImpl: () => reply({}) }).window.__TAURI_INTERNALS__.transformCallback(() => {})
  assert.notEqual(a, b)
  for (const id of [a, b]) assert.ok(id >= 1 && id < 2 ** 31)
})

test('a replayed event is delivered once and a reopened stream resumes with ?after', async () => {
  const { window } = boot({ fetchImpl: () => reply({}) })
  const internals = window.__TAURI_INTERNALS__
  const seen = []
  const handler = internals.transformCallback((event) => seen.push(event.payload))
  await internals.invoke('plugin:event|listen', { event: 'daily-journal-updated', handler })
  const first = FakeEventSource.last
  first.push({ type: 'event', event: 'daily-journal-updated', payload: 'one' }, 4)
  first.push({ type: 'event', event: 'daily-journal-updated', payload: 'again' }, 4)
  first.push({ type: 'event', event: 'daily-journal-updated', payload: 'old' }, 3)
  first.push({ type: 'event', event: 'daily-journal-updated', payload: 'two' }, 5)
  assert.deepEqual(seen, ['one', 'two'])

  // Permanent close: the shim probes, then reopens after its delay.
  const originalFetch = window.fetch
  first.readyState = 2
  first.onerror()
  await new Promise((done) => setTimeout(done, 3100))
  assert.equal(FakeEventSource.last.url, '/__lan/events?after=5')
  void originalFetch
})
