// Touch long-press as the stand-in for right-click. One implementation: the
// element's existing contextmenu handler is called with a contextmenu-shaped
// event, so every menu keeps a single code path.
//
// Android also fires `contextmenu` on a long-press; that event is routed into
// the same press (never a second open). Mouse input is left alone entirely.

export const LONG_PRESS_MS = 500
export const MOVE_TOLERANCE = 10
const SETTLE_MS = 400 // how long after release a touch click / contextmenu still belongs to the press

export function attachLongPress(el, handler, { delay = LONG_PRESS_MS, tolerance = MOVE_TOLERANCE } = {}) {
  let current = handler
  let timer = null
  let settle = null
  let origin = null
  let touching = false
  let fired = false

  const stopTimer = () => { clearTimeout(timer); timer = null; removeScroll() }
  const removeScroll = () => globalThis.document?.removeEventListener('scroll', cancel, true)
  const end = () => { touching = false; fired = false }

  function cancel() {
    stopTimer()
    origin = null
  }

  function fire(source) {
    if (fired || !origin) return
    fired = true
    const { clientX, clientY } = origin
    stopTimer()
    current({
      type: 'contextmenu', clientX, clientY, currentTarget: el, target: source?.target || el,
      preventDefault() {}, stopPropagation() {}
    })
  }

  function onDown(event) {
    clearTimeout(settle)
    if (event.pointerType === 'mouse') return end()
    touching = true
    fired = false
    origin = { clientX: event.clientX, clientY: event.clientY }
    timer = setTimeout(() => fire(event), delay)
    globalThis.document?.addEventListener('scroll', cancel, true)
  }

  function onMove(event) {
    if (!origin || !timer) return
    if (Math.hypot(event.clientX - origin.clientX, event.clientY - origin.clientY) > tolerance) cancel()
  }

  function onUp() {
    stopTimer()
    // The click (and Android's contextmenu) that belongs to this press arrives right after release.
    settle = setTimeout(end, SETTLE_MS)
  }

  function onCancel() {
    cancel()
    end()
  }

  function onContextMenu(event) {
    if (!touching && event.pointerType !== 'touch') return
    event.preventDefault()
    event.stopImmediatePropagation()
    fire(event)
  }

  function onClick(event) {
    if (!fired) return
    event.preventDefault()
    event.stopImmediatePropagation()
    end()
  }

  const listeners = [
    ['pointerdown', onDown], ['pointermove', onMove], ['pointerup', onUp], ['pointercancel', onCancel],
    ['contextmenu', onContextMenu, true], ['click', onClick, true]
  ]
  for (const [type, fn, capture] of listeners) el.addEventListener(type, fn, capture)

  return {
    update(next) { current = next },
    detach() {
      cancel()
      clearTimeout(settle)
      for (const [type, fn, capture] of listeners) el.removeEventListener(type, fn, capture)
    }
  }
}

const attached = new WeakMap()

/** `v-long-press="(event) => openMenu(event)"`: touch long-press runs the handler like a right-click. */
export const vLongPress = {
  mounted(el, { value }) { attached.set(el, attachLongPress(el, value)) },
  updated(el, { value }) { attached.get(el)?.update(value) },
  unmounted(el) { attached.get(el)?.detach(); attached.delete(el) }
}
