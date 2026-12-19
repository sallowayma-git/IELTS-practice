import assert from 'node:assert/strict'
import { test } from 'node:test'
import { routeScrollBehavior as scroll } from '../../../apps/writing-vue/src/utils/route-scroll.js'

const settings = { name: 'Settings', path: '/settings' }
const topics = { name: 'TopicManage', path: '/topics' }
const position = { left: 7, top: 900 }

function viewport(t) {
  const root = { clientHeight: 600, scrollHeight: 700 }
  const calls = []
  let notify
  globalThis.window = Object.assign(new EventTarget(), {
    history: { state: {} },
    scrollTo: (target) => calls.push(target)
  })
  globalThis.document = { scrollingElement: root, body: {} }
  globalThis.ResizeObserver = class {
    constructor(callback) { notify = callback }
    observe(element) { assert.equal(element, document.body) }
    disconnect() { notify = null }
  }
  t.after(() => {
    scroll(settings, settings)
    delete globalThis.ResizeObserver
    delete globalThis.document
    delete globalThis.window
  })
  return {
    calls,
    resize(height) { root.scrollHeight = height; notify?.() },
    observing: () => Boolean(notify)
  }
}

test('new pages reset, ordinary back restores both axes, hashes and filters stay local', (t) => {
  viewport(t).resize(2400)
  assert.deepEqual(scroll(settings, topics), { top: 0, left: 0, behavior: 'instant' })
  assert.equal(scroll(settings, topics, position), position)
  assert.equal(scroll({ ...settings, hash: '#settings-data' }, topics, position), false)
  assert.equal(scroll({ ...topics, query: { type: 'task1' } }, topics, position), false)
})

test('history entries with a saved list position, reading browse and exams retain their own logic', (t) => {
  viewport(t).resize(2400)
  const history = { name: 'History', path: '/history', fullPath: '/history?activity=writing' }
  window.history.state = { current: history.fullPath, practiceHistoryPosition: { document: 20, page: 800 } }
  assert.equal(scroll(history, settings, position), false)
  window.history.state.current = '/history?activity=reading'
  assert.equal(scroll(history, settings, position), position)
  assert.equal(scroll({ name: 'PracticeReadingReview', path: '/reading/review' }, settings, position), false)
  assert.equal(scroll({ name: 'PracticeLibrary', path: '/', query: { view: 'browse' } }, settings, position), false)
})

test('a delayed list restores the saved position once it is tall enough', async (t) => {
  const page = viewport(t)
  const pending = scroll(topics, settings, position)
  assert.ok(page.observing())
  page.resize(1000)
  assert.deepEqual(page.calls, [{ ...position, behavior: 'instant' }])
  page.resize(1600)
  assert.equal(await pending, position)
  assert.ok(!page.observing())
})

test('user input or another navigation cancels a pending restoration', async (t) => {
  const page = viewport(t)
  for (const event of ['wheel', 'pointerdown', 'touchstart', 'keydown', 'navigation']) {
    const pending = scroll(topics, settings, position)
    if (event === 'navigation') scroll(settings, topics)
    else window.dispatchEvent(new Event(event))
    assert.equal(await pending, false)
    assert.ok(!page.observing())
  }
})
