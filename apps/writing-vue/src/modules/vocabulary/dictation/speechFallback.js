// Offline fallbacks: Web Speech first, then the Windows voice through `vocab_dictation_word_audio`.
import { loadVocabDictationWordAudio } from '@/api/vocab-dictation-repository.js'

const hasSpeech = () => typeof window !== 'undefined' && Boolean(window.speechSynthesis)
  && typeof window.SpeechSynthesisUtterance === 'function'

const LANG = { us: 'en-US', uk: 'en-GB' }

function pickVoice(lang, localOnly = false) {
  const prefix = lang.slice(0, 2).toLowerCase()
  const voices = window.speechSynthesis.getVoices?.() || []
  const matching = voices.filter(voice => voice.lang?.toLowerCase().startsWith(prefix))
  return matching.find(voice => voice.lang === lang && voice.localService) || matching.find(voice => voice.localService) || (localOnly ? undefined : matching[0])
}

const VOICES_WAIT_MS = 500
const NEVER = { done: Promise.resolve(false), cancel() {} }

/** Voices load lazily in Chromium; wait for `voiceschanged` before the first choice. */
function voicesReady() {
  const synth = window.speechSynthesis
  if ((synth.getVoices?.() || []).length) return Promise.resolve()
  return new Promise((resolve) => {
    const finish = () => { synth.removeEventListener?.('voiceschanged', finish); resolve() }
    synth.addEventListener?.('voiceschanged', finish)
    setTimeout(finish, VOICES_WAIT_MS)
  })
}

/** A clip that never ends (stuck engine) is cut after about 1.5s plus 120ms per character. */
export function withWatchdog(handle, text) {
  const limit = 1500 + 120 * String(text ?? '').length
  let timer = null
  const timeout = new Promise((resolve) => { timer = setTimeout(() => { handle.cancel(); resolve(false) }, limit) })
  return { done: Promise.race([handle.done, timeout]).finally(() => clearTimeout(timer)), cancel: handle.cancel }
}

/** Resolves true when the utterance ended, false when it failed, timed out or was cancelled. */
export function speakWithSystemVoice(text, { lang = 'en-US', rate = 1, localOnly = false } = {}) {
  if (!hasSpeech() || !text) return NEVER
  let cancelled = false
  const done = voicesReady().then(() => (cancelled ? false : speakNow(text, lang, rate, localOnly)))
  const handle = { done, cancel() { cancelled = true; try { window.speechSynthesis.cancel() } catch { /* nothing to cancel */ } } }
  return withWatchdog(handle, text)
}

function speakNow(text, lang, rate, localOnly) {
  const voice = pickVoice(lang, localOnly)
  if (localOnly && !voice) return false
  const utterance = new window.SpeechSynthesisUtterance(text)
  utterance.lang = voice?.lang || lang
  if (voice) utterance.voice = voice
  utterance.rate = rate
  return new Promise((resolve) => {
    utterance.onend = () => resolve(true)
    utterance.onerror = () => resolve(false)
    try {
      window.speechSynthesis.cancel()
      window.speechSynthesis.speak(utterance)
    } catch {
      resolve(false)
    }
  })
}

export function accentLang(accent) {
  return LANG[accent] || LANG.us
}

export function hasEnglishVoice(lang) {
  return hasSpeech() && Boolean(pickVoice(lang, true))
}

export function hasSystemVoice(lang) {
  return hasSpeech() && Boolean(pickVoice(lang))
}

function decodeBase64(encoded) {
  return Uint8Array.from(atob(encoded), char => char.charCodeAt(0)).buffer
}

/** Windows SAPI audio through the host. Same handle shape as speakWithSystemVoice. */
export function playNativeWord(term, rate = 1) {
  const AudioCtx = typeof window !== 'undefined' ? window.AudioContext : undefined
  if (!AudioCtx) return NEVER
  let cancelled = false
  let source = null
  const context = new AudioCtx()
  const finish = () => { if (context.state !== 'closed') void context.close().catch(() => {}) }
  const done = Promise.all([context.resume(), loadVocabDictationWordAudio(term)])
    .then(async ([, encoded]) => {
      if (!encoded || cancelled) return false
      const buffer = await context.decodeAudioData(decodeBase64(encoded))
      if (cancelled) return false
      source = context.createBufferSource()
      source.buffer = buffer
      if (source.playbackRate) source.playbackRate.value = rate
      source.connect(context.destination)
      const ended = new Promise((resolve) => { source.onended = () => resolve(true) })
      source.start()
      return ended
    })
    .catch(() => false)
    .finally(finish)
  return withWatchdog({
    done,
    cancel() {
      cancelled = true
      try { source?.stop() } catch { /* already stopped */ }
      finish()
    }
  }, term)
}
