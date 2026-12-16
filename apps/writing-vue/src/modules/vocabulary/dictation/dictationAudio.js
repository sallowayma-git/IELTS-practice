// Word playback: Youdao audio first, then system speech, then the host's Windows voice.
import { spokenTerm } from './spellingMatch.js'
import { accentLang, hasEnglishVoice, playNativeWord, speakWithSystemVoice } from './speechFallback.js'

const LOAD_TIMEOUT_MS = 4000
const BREAKER_FAILURES = 3
const BREAKER_PAUSE_MS = 60000

// Shared by every player: after repeated Youdao failures stay offline for a while.
const breaker = { failures: 0, until: 0 }
let activePlayer = null

const online = () => Date.now() >= breaker.until

function noteOnline(ok) {
  breaker.failures = ok ? 0 : breaker.failures + 1
  if (breaker.failures >= BREAKER_FAILURES) {
    breaker.failures = 0
    breaker.until = Date.now() + BREAKER_PAUSE_MS
  }
}


export function wordAudioUrl(term, accent) {
  return `https://dict.youdao.com/dictvoice?audio=${encodeURIComponent(term)}&type=${accent === 'uk' ? 1 : 2}`
}

function makeAudio(term, settings) {
  if (typeof Audio === 'undefined') return null
  const audio = new Audio(wordAudioUrl(term, settings.accent))
  audio.preload = 'auto'
  audio.playbackRate = settings.playbackRate || 1
  return audio
}

/** Plays one <audio>; resolves true when it ended, false on any failure. */
function playAudio(audio, register) {
  return new Promise((resolve) => {
    if (!audio) return resolve(false)
    let timeout = null
    const settle = (ok) => {
      clearTimeout(timeout)
      audio.onended = audio.onerror = audio.onplaying = null
      resolve(ok)
    }
    register(() => { audio.pause(); settle(false) })
    timeout = setTimeout(() => { audio.pause(); settle(false) }, LOAD_TIMEOUT_MS)
    audio.onplaying = () => clearTimeout(timeout)
    audio.onended = () => settle(true)
    audio.onerror = () => settle(false)
    audio.play().catch(() => settle(false))
  })
}

/** settingsSource: a settings object or a getter returning the current one. */
export function createWordPlayer(settingsSource) {
  const read = typeof settingsSource === 'function' ? settingsSource : () => settingsSource
  let token = 0
  let cancelActive = null
  let preloaded = null
  const timers = new Set()
  const player = { onFinished: null, onUnavailable: null, play, playOnce, stop, preload, speakText, spellLetters }

  function stop() {
    if (activePlayer === player) activePlayer = null
    token++
    const cancel = cancelActive
    cancelActive = null
    cancel?.()
    for (const timer of [...timers]) timer.cancel()
  }

  function begin() {
    if (activePlayer !== player) activePlayer?.stop()
    stop()
    activePlayer = player
    return token
  }

  function wait(ms, run) {
    return new Promise((resolve) => {
      const timer = {
        cancel() { clearTimeout(timer.handle); timers.delete(timer); resolve(false) }
      }
      timer.handle = setTimeout(() => { timers.delete(timer); resolve(run === token) }, ms)
      timers.add(timer)
    })
  }

  function takeAudio(term, settings) {
    const key = `${term}|${settings.accent}`
    const ready = preloaded?.key === key ? preloaded.audio : null
    preloaded = null
    if (ready) ready.playbackRate = settings.playbackRate || 1
    return ready || makeAudio(term, settings)
  }

  async function systemFallback(term, settings, run) {
    const lang = accentLang(settings.accent)
    const rate = settings.playbackRate || 1
    const speak = () => speakWithSystemVoice(term, { lang, rate, localOnly: true })
    const native = () => playNativeWord(term, rate)
    const attempts = hasEnglishVoice(lang) ? [speak, native] : [native, speak]
    for (const attempt of attempts) {
      if (run !== token) return false
      try {
        const handle = attempt()
        cancelActive = handle.cancel
        if (await handle.done) return true
      } catch {
        // A missing audio device can throw before the voice starts.
      }
    }
    return false
  }

  async function playRepetition(term, run) {
    const settings = read()
    let played = false
    if (online()) {
      try {
        played = await playAudio(takeAudio(term, settings), cancel => { cancelActive = cancel })
      } catch {
        // Some webviews reject media creation or playback synchronously.
      }
    }
    if (run !== token) return false
    if (online()) noteOnline(played)
    if (played || await systemFallback(term, settings, run)) return run === token
    if (run === token) player.onUnavailable?.(term)
    return run === token
  }

  async function playOnce(term) {
    const run = begin()
    return playRepetition(spokenTerm(term), run)
  }

  async function play(rawTerm) {
    const term = spokenTerm(rawTerm)
    const run = begin()
    const { repetitions, intervalSeconds } = read()
    for (let n = 0; repetitions === 0 || n < repetitions; n++) {
      if (n > 0 && !(await wait(intervalSeconds * 1000, run))) return false
      if (!(await playRepetition(term, run))) return false
    }
    player.onFinished?.(term)
    return true
  }

  function preload(term) {
    const settings = read()
    const spoken = spokenTerm(term)
    const audio = spoken && online() ? makeAudio(spoken, settings) : null
    preloaded = audio ? { key: `${spoken}|${settings.accent}`, audio } : null
  }

  async function speakText(text, lang = 'en-US', rate = 1) {
    const run = begin()
    const handle = speakWithSystemVoice(text, { lang, rate })
    cancelActive = handle.cancel
    const ok = await handle.done
    return ok && run === token
  }

  function spellLetters(term) {
    const letters = [...spokenTerm(term)].filter(char => /\S/.test(char)).join(', ').toUpperCase()
    return speakText(letters, 'en-US', 0.8)
  }

  return player
}
