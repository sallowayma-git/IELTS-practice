let context = null

function audioContext() {
  if (context) return context
  const Ctor = globalThis.AudioContext || globalThis.webkitAudioContext
  if (!Ctor) return null
  context = new Ctor()
  return context
}

const RESUME_TIMEOUT_MS = 300

/** Resume the context if it is suspended; resolves true when running. Never rejects. */
async function running(ctx) {
  if (ctx.state === 'running') return true
  if (ctx.state === 'suspended') {
    await Promise.race([ctx.resume(), new Promise(resolve => setTimeout(resolve, RESUME_TIMEOUT_MS))])
  }
  return ctx.state === 'running'
}

/** Create/resume the shared AudioContext. Call from a user gesture; safe to call anytime, never throws. */
export async function unlockDictationAudio() {
  try {
    const ctx = audioContext()
    return ctx ? await running(ctx) : false
  } catch {
    return false
  }
}

function tone(ctx, { freq, start = 0, duration = 0.12, gain = 0.2, type = 'sine', freqEnd = freq }) {
  const osc = ctx.createOscillator()
  const amp = ctx.createGain()
  const t0 = ctx.currentTime + start
  osc.type = type
  osc.frequency.setValueAtTime(freq, t0)
  osc.frequency.linearRampToValueAtTime(freqEnd, t0 + duration)
  amp.gain.setValueAtTime(0.0001, t0)
  amp.gain.exponentialRampToValueAtTime(Math.max(gain, 0.0002), t0 + 0.01)
  amp.gain.exponentialRampToValueAtTime(0.0001, t0 + duration)
  osc.connect(amp).connect(ctx.destination)
  osc.start(t0)
  osc.stop(t0 + duration + 0.02)
}

const RECIPES = {
  key: v => [{ freq: 1800, freqEnd: 900, duration: 0.03, gain: 0.08 * v, type: 'square' }],
  correct: v => [
    { freq: 660, duration: 0.1, gain: 0.25 * v },
    { freq: 990, start: 0.09, duration: 0.16, gain: 0.25 * v }
  ],
  wrong: v => [{ freq: 150, freqEnd: 110, duration: 0.28, gain: 0.3 * v, type: 'sawtooth' }],
  complete: v => [523, 659, 784, 1046].map((freq, i) => ({ freq, start: i * 0.1, duration: 0.2, gain: 0.22 * v }))
}

function enabled(kind, settings) {
  if (kind === 'key') return !!settings?.keySound
  if (kind === 'complete') return !!settings?.completionSound
  return !!settings?.feedbackSound
}

function volumeOf(settings) {
  const raw = settings?.feedbackVolume
  const n = raw === null || raw === undefined || raw === '' ? 80 : Number(raw)
  return Math.min(100, Math.max(0, Number.isFinite(n) ? n : 80)) / 100
}

/**
 * Synthesized feedback sounds; respects the sound toggles and volume (0 = silent no-op), never throws.
 * Waits for a suspended context to resume before scheduling, so the first sound is not lost.
 */
export async function playDictationSound(kind, settings) {
  try {
    const recipe = RECIPES[kind]
    if (!recipe || !enabled(kind, settings)) return
    const volume = volumeOf(settings)
    if (volume === 0) return
    const ctx = audioContext()
    if (!ctx || !(await running(ctx))) return
    recipe(volume).forEach(note => tone(ctx, note))
  } catch {
    // Sound is decoration; a missing audio device must never break practice.
  }
}
