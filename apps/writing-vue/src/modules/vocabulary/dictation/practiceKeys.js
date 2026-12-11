// Keyboard routing. A bare modifier (Shift, Alt) fires on key-up and only if nothing was typed with it,
// so capital letters never trigger "skip". Inside the answer input a bare modifier only resolves while
// the input is empty. Keys aimed at dialogs, links, selects and (for Enter/Space) buttons are left alone.
import { isTypingTarget, resolveShortcut } from './dictationShortcuts.js'

const MODIFIERS = ['Shift', 'Alt', 'Control', 'Meta']
const ACTIVATION_KEYS = ['Enter', ' ']

const tagOf = event => String(event?.target?.tagName || '').toUpperCase()

export function isFormControl(target) {
  return ['INPUT', 'TEXTAREA', 'SELECT', 'BUTTON'].includes(String(target?.tagName || '').toUpperCase())
}

/** True when the key belongs to the focused control, not to the practice stage. */
export function ignoresKey(event) {
  const tag = tagOf(event)
  if (event?.target?.closest?.('[role="dialog"]')) return true
  if (tag === 'SELECT' || tag === 'A') return true
  return tag === 'BUTTON' && ACTIVATION_KEYS.includes(event.key)
}

export function createKeyRouter({ getShortcuts, getGroup, inputIsEmpty = () => true }) {
  let tap = null
  const resolve = (event, typing) => resolveShortcut(event, getShortcuts(), getGroup(), { typing })

  return {
    onKeyDown(event) {
      if (event.isComposing || ignoresKey(event)) return null
      if (MODIFIERS.includes(event.key)) {
        tap = event.key
        return null
      }
      tap = null
      return resolve(event, isTypingTarget(event))
    },
    onKeyUp(event) {
      if (!MODIFIERS.includes(event.key) || tap !== event.key || ignoresKey(event)) return null
      tap = null
      return resolve(event, isTypingTarget(event) && !inputIsEmpty())
    },
    reset() { tap = null }
  }
}

export function isPrintableKey(event) {
  return event.key.length === 1 && !event.ctrlKey && !event.metaKey && !event.altKey
}
