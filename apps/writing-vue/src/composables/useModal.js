import { nextTick, onBeforeUnmount, onMounted } from 'vue'

const TABBABLE = 'a[href], button:not([disabled]), input:not([disabled]):not([type="hidden"]), select:not([disabled]), textarea:not([disabled]), [tabindex]:not([tabindex="-1"])'

const usable = (node) => !!node && node !== document.body && node.isConnected && !node.disabled

/** Focus the first candidate that is still in the page and enabled; returns whether one took focus. */
export function focusFirstUsable(...candidates) {
  const target = candidates.find(usable)
  target?.focus({ preventScroll: true })
  return !!target
}

// ---- Escape: only the topmost open dialog answers. ----
const escapeStack = []

function onEscapeKey(event) {
  // IME composition (keyCode 229) and keys another handler already took are not ours.
  if (event.isComposing || event.keyCode === 229 || event.defaultPrevented) return
  if (event.key === 'Escape') escapeStack[escapeStack.length - 1]?.()
}

function bindEscape(handler) {
  onMounted(() => {
    if (!escapeStack.length) document.addEventListener('keydown', onEscapeKey)
    escapeStack.push(handler)
  })
  onBeforeUnmount(() => {
    const index = escapeStack.lastIndexOf(handler)
    if (index >= 0) escapeStack.splice(index, 1)
    if (!escapeStack.length) document.removeEventListener('keydown', onEscapeKey)
  })
}

// ---- Scrim: press and release must both land on the scrim itself. ----
function makeScrim(close) {
  let pressedOnScrim = false
  return {
    mousedown(event) {
      pressedOnScrim = event.target === event.currentTarget
    },
    click(event) {
      const dismiss = pressedOnScrim && event.target === event.currentTarget
      pressedOnScrim = false
      if (dismiss) close()
    }
  }
}

// ---- Focus: move in on open, trap Tab, restore on close. ----
function trapTab(el, event) {
  const items = [...el.querySelectorAll(TABBABLE)].filter((node) => node.getClientRects().length > 0)
  if (!items.length) return event.preventDefault()
  const active = document.activeElement
  const first = items[0]
  const last = items[items.length - 1]
  if (event.shiftKey && (active === first || !items.includes(active))) {
    event.preventDefault()
    last.focus()
  } else if (!event.shiftKey && (active === last || !el.contains(active))) {
    event.preventDefault()
    first.focus()
  }
}

function focusInside(el) {
  const target = el.querySelector('[data-autofocus]') || el.querySelector('h3')
  if (!target) return
  if (!target.matches(TABBABLE)) target.tabIndex = -1
  target.focus({ preventScroll: true })
}

function bindFocus(root, returnTo) {
  let trigger = null
  function onKeydown(event) {
    if (event.key !== 'Tab' || event.defaultPrevented) return
    // A dialog nested in this one's DOM has already handled its own Tab.
    event.stopPropagation()
    trapTab(root.value, event)
  }
  onMounted(() => {
    trigger = document.activeElement
    root.value.addEventListener('keydown', onKeydown)
    focusInside(root.value)
  })
  onBeforeUnmount(() => {
    root.value?.removeEventListener('keydown', onKeydown)
    const opener = trigger
    void nextTick(() => focusFirstUsable(returnTo?.(), opener))
  })
}

/**
 * Dismiss and keyboard contract shared by every modal dialog.
 *
 * - `close`   scrim click handler (a click is ignored unless press and release
 *             both hit the scrim). Callers own any "busy" guard inside `close`.
 * - `escape`  opt-in Escape handling: `true` calls `close`, a function replaces it,
 *             falsy leaves Escape alone. Only the topmost open dialog answers.
 * - `root`    opt-in focus handling, a template ref to the dialog's outermost
 *             element: focus moves to [data-autofocus] (else the h3) on open, Tab
 *             cycles inside, and focus returns on close to `returnTo()` (resolved
 *             after the DOM settled), else to whatever opened it.
 *
 * Returns `{ scrim }`; bind it as `<div v-on="scrim">`.
 */
export function useModal({ close, root = null, escape = false, returnTo = null }) {
  if (root) bindFocus(root, returnTo)
  if (escape) bindEscape(escape === true ? close : escape)
  return { scrim: makeScrim(close) }
}
