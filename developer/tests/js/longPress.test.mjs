import assert from 'node:assert/strict'
import { mock, test } from 'node:test'
import { attachLongPress, LONG_PRESS_MS } from '../../../apps/writing-vue/src/utils/long-press.js'

function fakeElement() {
  const listeners = new Map()
  return {
    addEventListener(type, fn, capture) { listeners.set(type, { fn, capture }) },
    removeEventListener(type) { listeners.delete(type) },
    has: (type) => listeners.has(type),
    fire(type, init = {}) {
      const event = { type, pointerType: 'touch', clientX: 10, clientY: 20, defaultPrevented: false, stopped: false, ...init,
        preventDefault() { this.defaultPrevented = true }, stopImmediatePropagation() { this.stopped = true } }
      listeners.get(type)?.fn(event)
      return event
    }
  }
}

function setup() {
  mock.timers.enable({ apis: ['setTimeout'] })
  const el = fakeElement()
  const opened = []
  const press = attachLongPress(el, (event) => opened.push(event))
  return { el, opened, press }
}

test('a held touch opens the menu at the touch point with a contextmenu-shaped event', () => {
  const { el, opened } = setup()
  el.fire('pointerdown')
  mock.timers.tick(LONG_PRESS_MS - 1)
  assert.equal(opened.length, 0)
  mock.timers.tick(1)
  assert.equal(opened.length, 1)
  assert.deepEqual([opened[0].type, opened[0].clientX, opened[0].clientY, opened[0].currentTarget === el], ['contextmenu', 10, 20, true])
  mock.timers.reset()
})

test('moving, releasing early or pointercancel cancel the press', () => {
  const { el, opened } = setup()
  el.fire('pointerdown')
  el.fire('pointermove', { clientX: 40 })
  mock.timers.tick(LONG_PRESS_MS)
  el.fire('pointerdown')
  el.fire('pointermove', { clientX: 12 })
  el.fire('pointerup')
  mock.timers.tick(LONG_PRESS_MS)
  el.fire('pointerdown')
  el.fire('pointercancel')
  mock.timers.tick(LONG_PRESS_MS)
  assert.equal(opened.length, 0)
  mock.timers.reset()
})

test('the click that follows a long-press is swallowed once; later clicks pass', () => {
  const { el, opened } = setup()
  el.fire('pointerdown')
  mock.timers.tick(LONG_PRESS_MS)
  el.fire('pointerup')
  const swallowed = el.fire('click')
  assert.equal(swallowed.defaultPrevented && swallowed.stopped, true)
  assert.equal(el.fire('click').stopped, false)
  assert.equal(opened.length, 1)
  mock.timers.reset()
})

test('Android contextmenu during the press is the same open, never a second one', () => {
  const { el, opened } = setup()
  el.fire('pointerdown')
  const early = el.fire('contextmenu')
  assert.equal(opened.length, 1)
  assert.equal(early.defaultPrevented && early.stopped, true)
  mock.timers.tick(LONG_PRESS_MS)
  el.fire('contextmenu')
  assert.equal(opened.length, 1)
  mock.timers.reset()
})

test('mouse input is untouched: no timer, contextmenu reaches the component', () => {
  const { el, opened } = setup()
  el.fire('pointerdown', { pointerType: 'mouse' })
  mock.timers.tick(LONG_PRESS_MS * 2)
  const menu = el.fire('contextmenu', { pointerType: 'mouse' })
  assert.equal(opened.length, 0)
  assert.equal(menu.defaultPrevented || menu.stopped, false)
  mock.timers.reset()
})

test('detach removes every listener and cancels a pending press', () => {
  const { el, opened, press } = setup()
  el.fire('pointerdown')
  press.detach()
  mock.timers.tick(LONG_PRESS_MS)
  assert.equal(opened.length, 0)
  assert.equal(['pointerdown', 'contextmenu', 'click'].some((type) => el.has(type)), false)
  mock.timers.reset()
})
