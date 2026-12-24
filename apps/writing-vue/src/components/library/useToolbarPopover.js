import { nextTick, onBeforeUnmount, onScopeDispose, readonly, ref } from 'vue'
import { focusFirstUsable } from '@/composables/useModal.js'
import { useOutsidePress } from '@/composables/useOutsidePress.js'

export function useMediaQuery(source) {
  const query = window.matchMedia(source)
  const matches = ref(query.matches)
  const update = (event) => { matches.value = event.matches }
  query.addEventListener('change', update)
  onScopeDispose(() => query.removeEventListener('change', update))
  return readonly(matches)
}

/** Non-modal popover: `box` holds the trigger (its first button) and the popup (its [tabindex="-1"]). */
export function useToolbarPopover(box) {
  const open = ref(false)
  // A dialog opened from inside the popup lives in its DOM and owns the keyboard.
  const holdsDialog = () => Boolean(box.value?.querySelector('dialog[open]'))

  function onKeydown(event) {
    if (event.key !== 'Escape' || event.defaultPrevented || holdsDialog()) return
    close()
    focusFirstUsable(box.value?.querySelector('button'))
  }
  function close() {
    open.value = false
    document.removeEventListener('keydown', onKeydown)
  }
  async function toggle() {
    if (open.value) return close()
    open.value = true
    document.addEventListener('keydown', onKeydown)
    await nextTick()
    box.value?.querySelector('[tabindex="-1"]')?.focus({ preventScroll: true })
  }
  // Choosing an action closes the menu; a checkbox or an open dialog keeps it.
  function dismiss(event) {
    if (open.value && event.target.closest('button, a') && !holdsDialog()) close()
  }
  // Done, scrim: return focus to the trigger.
  function closeToTrigger() {
    const wasOpen = open.value
    close()
    if (wasOpen) void nextTick(() => focusFirstUsable(box.value?.querySelector('button')))
  }

  useOutsidePress(box, () => { if (open.value) close() })
  onBeforeUnmount(close)
  return { open: readonly(open), toggle, close: closeToTrigger, dismiss }
}
