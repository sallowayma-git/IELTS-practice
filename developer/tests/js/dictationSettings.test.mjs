import assert from 'node:assert/strict'
import { register } from 'node:module'
import { test } from 'node:test'

// Resolve the Vite alias and stub the Tauri-backed preferences store for plain Node.
const src = new URL('../../../apps/writing-vue/src/', import.meta.url)
register('data:text/javascript,' + encodeURIComponent(`
  const stub = 'data:text/javascript,' + encodeURIComponent('export const readPreferenceStrict = async (k, f) => f; export const setPreferenceDurable = async () => {}; export const preferencesRevision = undefined')
  export function resolve(specifier, context, nextResolve) {
    if (specifier === '@/composables/useTauriPreferences.js') return { url: stub, shortCircuit: true }
    return nextResolve(specifier, context)
  }
`))
const dir = new URL('modules/vocabulary/dictation/', src)
const { DEFAULT_DICTATION_SETTINGS, normalizeDictationSettings } = await import(new URL('dictationSettings.js', dir))
const { comboFromEvent, createShortcutRecorder, findShortcutConflicts, findShortcutOwner, isTypingTarget, normalizeCombo, resolveShortcut } = await import(new URL('dictationShortcuts.js', dir))

test('normalize fills defaults and drops unknown keys', () => {
  const out = normalizeDictationSettings({ bogus: 1 })
  assert.deepEqual(out, { ...DEFAULT_DICTATION_SETTINGS, walkman: { ...DEFAULT_DICTATION_SETTINGS.walkman }, shortcuts: {} })
  assert.equal('bogus' in out, false)
})

test('normalize clamps and whitelists', () => {
  const out = normalizeDictationSettings({
    mode: 'nope', playbackRate: 3, repetitions: 99, intervalSeconds: 0, batchSize: 7,
    accent: 'fr', feedbackVolume: 500, shuffle: 'yes', walkman: { hideWord: false, x: 1 }, shortcuts: { replay: ' f2 ', bad: 3, markKnown: 'shift+ctrl+k' }
  })
  assert.equal(out.mode, 'dictation')
  assert.equal(out.playbackRate, 1)
  assert.equal(out.repetitions, 5)
  assert.equal(out.intervalSeconds, 1)
  assert.equal(out.batchSize, 30)
  assert.equal(out.accent, 'us')
  assert.equal(out.feedbackVolume, 100)
  assert.equal(out.shuffle, true)
  assert.deepEqual(out.walkman, { ...DEFAULT_DICTATION_SETTINGS.walkman, hideWord: false })
  assert.deepEqual(out.shortcuts, { markKnown: 'Ctrl+Shift+K', replay: 'F2' })
})

test('combos are ordered and bare modifiers are reported', () => {
  assert.equal(comboFromEvent({ key: 'k', ctrlKey: true, shiftKey: true }), 'Ctrl+Shift+K')
  assert.equal(comboFromEvent({ key: 'Shift', shiftKey: true }), 'Shift')
  assert.equal(comboFromEvent({ key: 'Alt', altKey: true }), 'Alt')
})

test('shortcut resolution honors overrides and groups', () => {
  const tab = { key: 'Tab' }
  assert.equal(resolveShortcut(tab, {}, 'dictation'), 'replay')
  assert.equal(resolveShortcut(tab, { replay: 'F2' }, 'dictation'), null)
  assert.equal(resolveShortcut({ key: 'F2' }, { replay: 'F2' }, 'dictation'), 'replay')
  assert.equal(resolveShortcut({ key: 'ArrowUp' }, {}, 'walkman'), 'walkmanPrevious')
  assert.equal(resolveShortcut({ key: 'ArrowUp' }, {}, 'dictation'), 'previous')
})

test('conflicts are detected only inside a group', () => {
  assert.deepEqual(findShortcutConflicts({}), [])
  const found = findShortcutConflicts({ replay: 'Enter' })
  assert.equal(found.length, 1)
  assert.equal(found[0].combo, 'Enter')
  assert.deepEqual([...found[0].actionIds].sort(), ['replay', 'retryWrong'])
  assert.deepEqual(findShortcutConflicts({ walkmanNext: 'Tab' }), [])
})

test('numeric fields treat null, empty, boolean and junk as missing', () => {
  for (const bad of [null, '', true, false, 'abc', '  ', undefined]) {
    const out = normalizeDictationSettings({ playbackRate: bad, batchSize: bad, repetitions: bad, intervalSeconds: bad, feedbackVolume: bad })
    assert.equal(out.playbackRate, 1)
    assert.equal(out.batchSize, 30)
    assert.equal(out.repetitions, 2)
    assert.equal(out.intervalSeconds, 2)
    assert.equal(out.feedbackVolume, 80)
  }
  const ok = normalizeDictationSettings({ playbackRate: '1.2', batchSize: 0, repetitions: 0, feedbackVolume: '0' })
  assert.equal(ok.playbackRate, 1.2)
  assert.equal(ok.batchSize, 0)
  assert.equal(ok.repetitions, 0)
  assert.equal(ok.feedbackVolume, 0)
})

test('shortcut overrides keep known ids, normalize and cap length', () => {
  const out = normalizeDictationSettings({ shortcuts: {
    nope: 'F1', replay: 'f3', favorite: 'meta+alt+q', toggleExample: 'x'.repeat(41), skipWrong: 'shift', choice1: 'esc'
  } })
  assert.deepEqual(out.shortcuts, { replay: 'F3', favorite: 'Alt+Meta+Q', skipWrong: 'Shift', choice1: 'Escape' })
  assert.equal(normalizeCombo('ctrl+ +'), '')
  assert.equal(normalizeCombo('Ctrl++'), 'Ctrl++')
  assert.equal(normalizeCombo('garbage'), '')
})

test('comboFromEvent uses code and rejects unbindable keys', () => {
  assert.equal(comboFromEvent({ key: 'l', code: 'KeyL', ctrlKey: true }), 'Ctrl+L')
  assert.equal(comboFromEvent({ key: '!', code: 'Digit1', shiftKey: true }), 'Shift+1')
  assert.equal(comboFromEvent({ key: '1', code: 'Numpad1' }), '1')
  assert.equal(comboFromEvent({ key: ' ', code: 'Space' }), 'Space')
  for (const key of ['AltGraph', 'Dead', 'Process', 'Unidentified', 'CapsLock']) assert.equal(comboFromEvent({ key }), null)
  assert.equal(comboFromEvent({ key: 'q', code: 'KeyQ', ctrlKey: true, altKey: true, getModifierState: m => m === 'AltGraph' }), null)
  assert.equal(comboFromEvent({ key: 'Control' }), 'Ctrl')
  assert.equal(comboFromEvent({ key: 'Meta' }), 'Meta')
})

test('resolveShortcut ignores IME and repeat, and typing mode blocks text combos', () => {
  const key1 = { key: '1', code: 'Digit1' }
  assert.equal(resolveShortcut(key1, {}, 'dictation'), 'choice1')
  assert.equal(resolveShortcut({ ...key1, isComposing: true }, {}, 'dictation'), null)
  assert.equal(resolveShortcut({ ...key1, keyCode: 229 }, {}, 'dictation'), null)
  assert.equal(resolveShortcut({ ...key1, repeat: true }, {}, 'dictation'), null)
  assert.equal(resolveShortcut(key1, {}, 'dictation', { typing: true }), null)
  assert.equal(resolveShortcut({ key: 'Shift' }, {}, 'dictation'), 'skipWrong')
  assert.equal(resolveShortcut({ key: 'Shift' }, {}, 'dictation', { typing: true }), null)
  assert.equal(resolveShortcut({ key: 'q', code: 'KeyQ' }, { favorite: 'Q' }, 'dictation', { typing: true }), null)
  assert.equal(resolveShortcut({ key: 'q', code: 'KeyQ' }, { favorite: 'Q' }, 'dictation'), 'favorite')
  for (const e of [{ key: 'Tab' }, { key: 'Enter' }, { key: 'ArrowUp' }, { key: 'l', code: 'KeyL', ctrlKey: true }]) {
    assert.notEqual(resolveShortcut(e, {}, 'dictation', { typing: true }), null)
  }
  assert.equal(resolveShortcut({ key: 'Alt' }, {}, 'walkman', { typing: true }), 'walkmanPause')
})

test('isTypingTarget recognizes text entry elements', () => {
  assert.equal(isTypingTarget({ target: { tagName: 'INPUT', type: 'text' } }), true)
  assert.equal(isTypingTarget({ target: { tagName: 'TEXTAREA' } }), true)
  assert.equal(isTypingTarget({ target: { tagName: 'DIV', isContentEditable: true } }), true)
  assert.equal(isTypingTarget({ target: { tagName: 'BUTTON' } }), false)
  assert.equal(isTypingTarget({ target: { tagName: 'INPUT', type: 'checkbox' } }), false)
  assert.equal(isTypingTarget({}), false)
})

test('recorder: modifiers never commit on keydown, bare modifier commits on keyup', () => {
  const r = createShortcutRecorder()
  assert.equal(r.keydown({ key: 'Control', ctrlKey: true }), null)
  assert.equal(r.keydown({ key: 'l', code: 'KeyL', ctrlKey: true }), 'Ctrl+L')
  assert.equal(r.keyup({ key: 'Control' }), null)
  assert.equal(r.keydown({ key: 'Shift', shiftKey: true }), null)
  assert.equal(r.keydown({ key: 'Shift', shiftKey: true, repeat: true }), null)
  assert.equal(r.keyup({ key: 'Shift' }), 'Shift')
  r.keydown({ key: 'Alt', altKey: true })
  r.keydown({ key: 'Shift', altKey: true, shiftKey: true })
  assert.equal(r.keyup({ key: 'Shift' }), null)
  assert.equal(r.keyup({ key: 'Alt' }), null)
  r.keydown({ key: 'Alt', altKey: true })
  assert.equal(r.keyup({ key: 'Alt' }), 'Alt')
})

test('conflicts compare normalized combos, list every owner, and owner lookup works', () => {
  const found = findShortcutConflicts({ replay: 'enter', previous: 'ctrl+l' })
  const byCombo = Object.fromEntries(found.map(c => [c.combo, [...c.actionIds].sort()]))
  assert.deepEqual(byCombo.Enter, ['replay', 'retryWrong'])
  assert.deepEqual(byCombo['Ctrl+L'], ['previous', 'toggleWordList'])
  assert.deepEqual(findShortcutConflicts({ choice2: '1', choice3: '1' }).map(c => c.actionIds.length), [3])
  assert.equal(findShortcutOwner({}, 'dictation', 'ctrl+i', 'replay'), 'toggleExample')
  assert.equal(findShortcutOwner({}, 'dictation', 'Ctrl+I', 'toggleExample'), null)
  assert.equal(findShortcutOwner({}, 'walkman', 'Ctrl+I'), null)
})
