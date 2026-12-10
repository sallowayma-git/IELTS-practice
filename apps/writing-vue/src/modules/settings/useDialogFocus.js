import { nextTick, onBeforeUnmount, onMounted } from 'vue'

const TABBABLE = 'a[href], button:not([disabled]), input:not([disabled]):not([type="hidden"]), select:not([disabled]), textarea:not([disabled]), [tabindex]:not([tabindex="-1"])'

const usable = (node) => !!node && node !== document.body && node.isConnected && !node.disabled

/** Focus the first candidate that is still in the page and enabled; returns whether one took focus. */
export function focusFirstUsable(...candidates) {
  const target = candidates.find(usable)
  target?.focus({ preventScroll: true })
  return !!target
}

/**
 * Keyboard contract of every settings dialog: focus moves in on open (the
 * [data-autofocus] control, else the heading), Tab cycles inside the dialog,
 * and focus returns on close to `returnTo()` (resolved after the DOM settled,
 * so a control that was re-enabled by the action is eligible), else to whatever opened it.
 * `root` is a template ref to the dialog's outermost element.
 */
export function useDialogFocus(root, { returnTo = null } = {}) {
  let trigger = null

  function onKeydown(event) {
    if (event.key !== 'Tab' || event.defaultPrevented) return
    const el = root.value
    // A dialog nested in this one's DOM has already handled its own Tab.
    event.stopPropagation()
    const items = [...el.querySelectorAll(TABBABLE)].filter((node) => node.getClientRects().length > 0)
    if (!items.length) return event.preventDefault()
    const active = document.activeElement
    if (event.shiftKey && (active === items[0] || !items.includes(active))) {
      event.preventDefault()
      items[items.length - 1].focus()
    } else if (!event.shiftKey && (active === items[items.length - 1] || !el.contains(active))) {
      event.preventDefault()
      items[0].focus()
    }
  }

  onMounted(() => {
    const el = root.value
    trigger = document.activeElement
    el.addEventListener('keydown', onKeydown)
    const target = el.querySelector('[data-autofocus]') || el.querySelector('h3')
    if (!target) return
    if (!target.matches(TABBABLE)) target.tabIndex = -1
    target.focus({ preventScroll: true })
  })

  onBeforeUnmount(() => {
    root.value?.removeEventListener('keydown', onKeydown)
    const opener = trigger
    void nextTick(() => focusFirstUsable(returnTo?.(), opener))
  })
}
