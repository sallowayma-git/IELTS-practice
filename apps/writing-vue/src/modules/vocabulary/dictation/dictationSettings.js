import { isRef, readonly, ref, watch } from 'vue'
import { preferencesRevision, readPreferenceStrict, setPreferenceDurable } from '@/composables/useTauriPreferences.js'
import { SHORTCUT_ACTION_IDS, normalizeCombo } from './dictationShortcuts.js'

export const DICTATION_SETTINGS_KEY = 'vocabulary-dictation-settings'
export const DICTATION_MODES = ['smart', 'dictation', 'listen_choice', 'word_choice', 'recall', 'walkman']
export const PLAYBACK_RATES = [0.6, 0.8, 1, 1.2, 1.4, 1.6]
export const BATCH_SIZES = [10, 20, 30, 50, 100, 0]
const ACCENTS = ['us', 'uk']

export const DEFAULT_DICTATION_SETTINGS = Object.freeze({
  mode: 'dictation',
  wrongWordLoop: true,
  retypeOnWrong: false,
  keepAnswerUntilEnter: false,
  playbackRate: 1,
  repetitions: 2,
  continuous: false,
  intervalSeconds: 2,
  shuffle: true,
  autoSubmitWhenCorrect: true,
  batchSize: 30,
  accent: 'us',
  speakAfterCorrectRecall: true,
  keySound: false,
  feedbackSound: true,
  feedbackVolume: 80,
  completionSound: true,
  showAnswer: false,
  showExample: true,
  showPhonetic: false,
  showMeaning: true,
  largeFont: false,
  walkman: Object.freeze({ speakWord: true, speakMeaning: false, spellLetters: false, hideWord: true, hideMeaning: true }),
  shortcuts: Object.freeze({})
})

const D = DEFAULT_DICTATION_SETTINGS
const bool = (value, fallback) => (typeof value === 'boolean' ? value : fallback)
const oneOf = (value, list, fallback) => (list.includes(value) ? value : fallback)

// null / '' / booleans / non-numeric strings are "missing", never 0.
function num(value) {
  if (typeof value === 'number') return value
  return typeof value === 'string' && value.trim() !== '' ? Number(value) : NaN
}

function int(value, min, max, fallback) {
  const n = num(value)
  if (!Number.isFinite(n)) return fallback
  return Math.min(max, Math.max(min, Math.round(n)))
}

function normalizeWalkman(raw) {
  const source = raw && typeof raw === 'object' ? raw : {}
  return Object.fromEntries(Object.keys(D.walkman).map(key => [key, bool(source[key], D.walkman[key])]))
}

function normalizeShortcuts(raw) {
  const source = raw && typeof raw === 'object' ? raw : {}
  return Object.fromEntries(SHORTCUT_ACTION_IDS
    .map(id => [id, normalizeCombo(source[id])])
    .filter(([, combo]) => combo))
}

function normalizeBooleans(source) {
  const flags = Object.keys(D).filter(key => typeof D[key] === 'boolean')
  return Object.fromEntries(flags.map(key => [key, bool(source[key], D[key])]))
}

/** Clamp and whitelist every field, fill defaults, drop unknown keys. Pure. */
export function normalizeDictationSettings(raw) {
  const source = raw && typeof raw === 'object' ? raw : {}
  return {
    ...normalizeBooleans(source),
    mode: oneOf(source.mode, DICTATION_MODES, D.mode),
    playbackRate: oneOf(num(source.playbackRate), PLAYBACK_RATES, D.playbackRate),
    repetitions: int(source.repetitions, 0, 5, D.repetitions),
    intervalSeconds: int(source.intervalSeconds, 1, 7, D.intervalSeconds),
    batchSize: oneOf(num(source.batchSize), BATCH_SIZES, D.batchSize),
    accent: oneOf(source.accent, ACCENTS, D.accent),
    feedbackVolume: int(source.feedbackVolume, 0, 100, D.feedbackVolume),
    walkman: normalizeWalkman(source.walkman),
    shortcuts: normalizeShortcuts(source.shortcuts)
  }
}

function mergePatch(current, patch) {
  return {
    ...current,
    ...patch,
    walkman: { ...current.walkman, ...(patch?.walkman || {}) },
    // shortcuts: null clears every override.
    shortcuts: patch?.shortcuts === null ? {} : { ...current.shortcuts, ...(patch?.shortcuts || {}) }
  }
}

// Module-level singleton: every component shares one settings ref.
const state = ref(normalizeDictationSettings(null))
const settings = readonly(state)
let readyPromise = null
let saveChain = Promise.resolve()

function load() {
  if (!readyPromise) {
    const request = readPreferenceStrict(DICTATION_SETTINGS_KEY, null)
      .then(saved => {
        if (readyPromise === request) state.value = normalizeDictationSettings(saved)
      })
      .catch(error => {
        if (readyPromise === request) readyPromise = null
        throw error
      })
    readyPromise = request
    request.catch(() => {}) // callers that ignore `ready` must not trigger unhandled rejections
  }
  return readyPromise
}

// Re-read from storage after the preferences cache was replaced (e.g. a backup restore).
if (isRef(preferencesRevision)) {
  watch(preferencesRevision, () => {
    if (!readyPromise) return
    readyPromise = null
    state.value = normalizeDictationSettings(null)
    void load()
  }, { flush: 'sync' })
}

function commit(next, request) {
  state.value = next
  const run = saveChain.catch(() => {}).then(() => {
    if (readyPromise !== request) throw new Error('Dictation settings changed before the save')
    return setPreferenceDurable(DICTATION_SETTINGS_KEY, next)
  })
  saveChain = run
  return run
}

// Without a successful read we must never write: that would overwrite stored data with defaults.
async function apply(change) {
  const request = load()
  try {
    await request
    if (request !== readyPromise) throw new Error('Dictation settings changed during the read')
  } catch (cause) {
    throw new Error('Dictation settings could not be loaded; the change was not saved', { cause })
  }
  return commit(normalizeDictationSettings(change(state.value)), request)
}

function update(patch) {
  return apply(current => mergePatch(current, patch))
}

function reset() {
  return apply(() => null)
}

export function useDictationSettings() {
  return { settings, ready: load(), update, reset }
}
