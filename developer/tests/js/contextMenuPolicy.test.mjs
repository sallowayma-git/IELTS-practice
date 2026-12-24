import assert from 'node:assert/strict'
import { test } from 'node:test'

class FakeElement {
  constructor({ matches = false } = {}) { this.matches = matches }
  closest() { return this.matches ? this : null }
}
class FakeInput extends FakeElement {
  constructor(type) { super(); this.type = type }
}
globalThis.Element = FakeElement
globalThis.HTMLElement = FakeElement
globalThis.HTMLInputElement = FakeInput
globalThis.HTMLTextAreaElement = class extends FakeElement {}

const { shouldBlockContextMenu } = await import('../../../apps/writing-vue/src/utils/context-menu.js')

test('desktop policy: block everywhere except text inputs', () => {
  assert.equal(shouldBlockContextMenu({ pointerType: 'mouse', target: new FakeElement() }), true)
  assert.equal(shouldBlockContextMenu({ pointerType: '', target: new FakeElement() }), true)
  assert.equal(shouldBlockContextMenu({ pointerType: 'mouse', target: new FakeInput('text') }), false)
  assert.equal(shouldBlockContextMenu({ pointerType: 'mouse', target: new FakeInput('checkbox') }), true)
})

test('touch long-press on passage text is left alone so selection survives', () => {
  assert.equal(shouldBlockContextMenu({ pointerType: 'touch', target: new FakeElement() }), false)
})

test('touch long-press on links, images and buttons still has no native menu', () => {
  assert.equal(shouldBlockContextMenu({ pointerType: 'touch', target: new FakeElement({ matches: true }) }), true)
})

test('tablet drag options open no menu; passage text and inputs keep theirs', (t) => {
  const option = new FakeElement()
  option.closest = (selectors) => (selectors.includes('.drag-item') ? option : null)
  const held = (target) => shouldBlockContextMenu({ pointerType: 'touch', target })
  assert.equal(held(option), false, 'desktop keeps the old policy')
  globalThis.window = { __LAN_MODE__: true }
  t.after(() => { delete globalThis.window })
  assert.equal(held(option), true)
  assert.equal(held(new FakeElement()), false)
  assert.equal(held(new FakeInput('text')), false)
})

test('a highlight with role="button" keeps text selection on the tablet, not on desktop', (t) => {
  const highlight = new FakeElement()
  highlight.closest = (selectors) => selectors.split(', ').includes('[role="button"]') ? highlight : null
  const held = () => shouldBlockContextMenu({ pointerType: 'touch', target: highlight })
  assert.equal(held(), true, 'desktop treats it as a button')
  globalThis.window = { __LAN_MODE__: true }
  t.after(() => { delete globalThis.window })
  assert.equal(held(), false)
})
