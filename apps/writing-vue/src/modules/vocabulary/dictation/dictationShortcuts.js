// Pure shortcut model: action ids, combo parsing/normalization, event -> combo, resolution.
// No imports on purpose: dictationSettings.js depends on this file, never the other way round.
const MODIFIER_KEYS = ['Control', 'Alt', 'Shift', 'Meta']
const MODIFIER_ORDER = ['Ctrl', 'Alt', 'Shift', 'Meta']
const MODIFIER_ALIASES = { ctrl: 'Ctrl', control: 'Ctrl', alt: 'Alt', option: 'Alt', shift: 'Shift', meta: 'Meta', cmd: 'Meta', command: 'Meta', win: 'Meta' }
const IGNORED_KEYS = ['AltGraph', 'Dead', 'Process', 'Unidentified', 'CapsLock']
const MAX_COMBO_LENGTH = 40

const NAMED_KEYS = ['ArrowUp', 'ArrowDown', 'ArrowLeft', 'ArrowRight', 'Tab', 'Enter', 'Escape', 'Backspace', 'Delete',
  'Home', 'End', 'PageUp', 'PageDown', 'Insert', 'Space', ...Array.from({ length: 12 }, (_, i) => `F${i + 1}`)]
const NAMED_LOOKUP = new Map([
  ...NAMED_KEYS.map(name => [name.toLowerCase(), name]),
  ['esc', 'Escape'], ['return', 'Enter'], ['up', 'ArrowUp'], ['down', 'ArrowDown'], ['left', 'ArrowLeft'], ['right', 'ArrowRight'], [' ', 'Space']
])

const dictation = (id, defaultKey) => ({ id, defaultKey, group: 'dictation', labelKey: `dictation-settings.shortcut-${id}` })
const walkman = (id, defaultKey) => ({ id, defaultKey, group: 'walkman', labelKey: `dictation-settings.shortcut-${id}` })

export const DICTATION_SHORTCUT_ACTIONS = Object.freeze([
  dictation('previous', 'ArrowUp'),
  dictation('markKnown', 'Ctrl+ArrowRight'),
  dictation('toggleWordList', 'Ctrl+L'),
  dictation('replay', 'Tab'),
  dictation('toggleExample', 'Ctrl+I'),
  dictation('retryWrong', 'Enter'),
  dictation('skipWrong', 'Shift'),
  dictation('choice1', '1'),
  dictation('choice2', '2'),
  dictation('choice3', '3'),
  dictation('choice4', '4'),
  dictation('choice5', '5'),
  dictation('favorite', 'Ctrl+Q'),
  dictation('revealPhonetic', 'Ctrl+Y'),
  walkman('walkmanNext', 'ArrowDown'),
  walkman('walkmanPrevious', 'ArrowUp'),
  walkman('walkmanPause', 'Alt')
])

export const SHORTCUT_ACTION_IDS = Object.freeze(DICTATION_SHORTCUT_ACTIONS.map(action => action.id))

function canonicalKey(raw) {
  if (raw.length === 1) return raw === ' ' ? 'Space' : raw.toUpperCase()
  return NAMED_LOOKUP.get(raw.toLowerCase()) || ''
}

/** Split 'Ctrl+Shift+K' -> { mods: ['Ctrl','Shift'], key: 'K' }; null when unparsable. Handles the '+' key. */
function parseCombo(raw) {
  if (typeof raw !== 'string') return null
  const text = raw.trim()
  if (!text || text.length > MAX_COMBO_LENGTH) return null
  const plus = text === '+' || text.endsWith('++')
  const parts = plus ? text.slice(0, -1).split('+').filter(Boolean) : text.split('+')
  const last = plus ? '+' : parts.pop().trim()
  const mods = new Set()
  for (const part of parts) {
    const mod = MODIFIER_ALIASES[part.trim().toLowerCase()]
    if (!mod) return null
    mods.add(mod)
  }
  const lastMod = MODIFIER_ALIASES[last.toLowerCase()]
  if (lastMod) return { mods: [...mods, lastMod], key: '' }
  const key = canonicalKey(last)
  return key ? { mods: [...mods], key } : null
}

/** Canonical combo string (modifier order Ctrl, Alt, Shift, Meta; canonical key name) or '' when invalid. */
export function normalizeCombo(raw) {
  const parsed = parseCombo(raw)
  if (!parsed) return ''
  const mods = MODIFIER_ORDER.filter(mod => parsed.mods.includes(mod))
  return [...mods, parsed.key].filter(Boolean).join('+')
}

/** Is this keyboard event a lone modifier key press (Control/Alt/Shift/Meta)? */
export const isModifierEvent = event => MODIFIER_KEYS.includes(event?.key)

function mainKey(event) {
  const code = event.code || ''
  const letter = /^Key([A-Z])$/.exec(code)
  if (letter) return letter[1]
  const digit = /^(?:Digit|Numpad)(\d)$/.exec(code)
  if (digit) return digit[1]
  return canonicalKey(event.key) || event.key
}

/**
 * 'Ctrl+Shift+K' style combo, or null when the event cannot be bound (AltGraph, dead keys, IME, CapsLock).
 * Letters and digits come from event.code so the combo is layout independent.
 * A lone modifier press yields 'Ctrl' / 'Alt' / 'Shift' / 'Meta'; recording logic decides what to do with it.
 */
export function comboFromEvent(event) {
  const key = event?.key
  if (!key || IGNORED_KEYS.includes(key)) return null
  if (typeof event.getModifierState === 'function' && event.getModifierState('AltGraph')) return null
  if (MODIFIER_KEYS.includes(key)) return key === 'Control' ? 'Ctrl' : key
  const parts = []
  if (event.ctrlKey) parts.push('Ctrl')
  if (event.altKey) parts.push('Alt')
  if (event.shiftKey) parts.push('Shift')
  if (event.metaKey) parts.push('Meta')
  return [...parts, mainKey(event)].join('+')
}

/**
 * Records one binding: commits on the first non-modifier keydown (with the held modifiers), or on the keyup of a
 * modifier pressed alone (so 'Shift' / 'Alt' stay bindable). Modifier keydowns never commit by themselves.
 * Both methods return the committed combo or null.
 */
export function createShortcutRecorder() {
  let armed = ''
  let dirty = false
  const reset = () => { armed = ''; dirty = false }
  return {
    reset,
    keydown(event) {
      if (event?.repeat) return null
      const combo = comboFromEvent(event)
      if (!combo) return null
      if (isModifierEvent(event)) {
        armed = dirty ? '' : combo
        dirty = true
        return null
      }
      reset()
      return combo
    },
    keyup(event) {
      const combo = isModifierEvent(event) ? comboFromEvent(event) : null
      const hit = combo && combo === armed ? combo : null
      reset()
      return hit
    }
  }
}

/** True when the event originates from a text-entry element (input, textarea, contenteditable). */
export function isTypingTarget(event) {
  const target = event?.target
  if (!target) return false
  if (target.isContentEditable === true) return true
  const editable = target.getAttribute?.('contenteditable')
  if (editable !== null && editable !== undefined && editable !== 'false') return true
  const tag = String(target.tagName || '').toUpperCase()
  if (tag === 'TEXTAREA') return true
  if (tag !== 'INPUT') return false
  return !['button', 'checkbox', 'radio', 'range', 'submit', 'reset', 'file', 'color', 'image'].includes(String(target.type || '').toLowerCase())
}

const bindingOf = (overrides, action) => normalizeCombo(overrides?.[action.id]) || action.defaultKey

/** Map combo -> actionId for one group (defaults overlaid by overrides). First action wins on a clash. */
function groupBindings(overrides, group) {
  const map = new Map()
  for (const action of DICTATION_SHORTCUT_ACTIONS) {
    if (action.group !== group) continue
    const combo = bindingOf(overrides, action)
    if (!map.has(combo)) map.set(combo, action.id)
  }
  return map
}

/** -> { dictation: Map, walkman: Map } */
export function shortcutBindings(overrides) {
  return { dictation: groupBindings(overrides, 'dictation'), walkman: groupBindings(overrides, 'walkman') }
}

/** Id of the action in `group` (other than `exceptId`) that already uses `combo`, or null. */
export function findShortcutOwner(overrides, group, combo, exceptId = '') {
  const wanted = normalizeCombo(combo)
  const hit = DICTATION_SHORTCUT_ACTIONS.find(action =>
    action.group === group && action.id !== exceptId && bindingOf(overrides, action) === wanted)
  return hit ? hit.id : null
}

/** A combo that would type a character: no Ctrl/Alt/Meta and a single-character key (incl. Space), or bare Shift. */
function producesText(combo) {
  const parsed = parseCombo(combo)
  if (!parsed) return false
  if (parsed.mods.some(mod => mod === 'Ctrl' || mod === 'Alt' || mod === 'Meta')) return false
  return parsed.key === '' ? parsed.mods.includes('Shift') : parsed.key.length === 1 || parsed.key === 'Space'
}

/**
 * Resolve a keyboard event to an action id for `group`, or null.
 * Always null while an IME composes (isComposing / keyCode 229) and for auto-repeat.
 * With `{ typing: true }` (focus is in the answer input) combos that would type text - a bare printable character,
 * a bare digit, Shift+character or bare 'Shift' - never resolve; Ctrl/Alt/Meta combos, Tab, Enter, Escape, arrows
 * and function keys still do.
 */
export function resolveShortcut(event, overrides, group, { typing = false } = {}) {
  if (!event || event.isComposing || event.keyCode === 229 || event.repeat) return null
  const combo = comboFromEvent(event)
  if (!combo) return null
  if (typing && producesText(combo)) return null
  return groupBindings(overrides, group).get(combo) ?? null
}

/** Combos bound to more than one action inside the same group: [{ combo, actionIds }]. */
export function findShortcutConflicts(overrides) {
  const buckets = new Map()
  for (const action of DICTATION_SHORTCUT_ACTIONS) {
    const combo = bindingOf(overrides, action)
    const key = `${action.group}\u0000${combo}`
    const bucket = buckets.get(key) || { combo, actionIds: [] }
    bucket.actionIds.push(action.id)
    buckets.set(key, bucket)
  }
  return [...buckets.values()].filter(bucket => bucket.actionIds.length > 1)
}
