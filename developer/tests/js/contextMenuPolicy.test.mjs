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
