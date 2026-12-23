import { t } from '../../../i18n/index.js'
import { ref } from 'vue'

export function useDraftSaveQueue(write, delay = 800) {
  const error = ref('')
  const saving = ref(false)
  let version = 0
  let saved = 0
  let generation = 0
  let stored = false
  let timer
  let inFlight

  function clearTimer() {
    clearTimeout(timer)
    timer = undefined
  }

  function flush() {
    clearTimer()
    if (inFlight) return inFlight
    if (saved === version) return Promise.resolve(true)
    saving.value = true
    inFlight = Promise.resolve().then(async () => {
      while (saved !== version) {
        const target = version
        const current = generation
        try {
          await write()
        } catch (failure) {
          if (current !== generation) continue
          error.value = failure?.message || String(failure) || t('reading.try-again-later')
          return false
        }
        if (current === generation) {
          saved = target
          stored = true
          error.value = ''
        }
      }
      return true
    }).finally(() => {
      inFlight = undefined
      saving.value = false
      if (saved !== version && !error.value && timer == null) timer = setTimeout(flush, delay)
    })
    return inFlight
  }

  function schedule() {
    version++
    // Keep a deadline even when playback sends position updates continuously.
    if (timer == null && !inFlight) timer = setTimeout(flush, delay)
  }

  function save() {
    version++
    return flush()
  }

  // Annotations need a durable parent row, not another upload of the answers.
  function markStored() {
    stored = true
  }

  function ensureStored() {
    if (stored) return Promise.resolve(true)
    return saved === version ? save() : flush()
  }

  function reset() {
    clearTimer()
    generation++
    stored = false
    saved = version
    error.value = ''
  }

  return { error, saving, schedule, save, flush, reset, markStored, ensureStored }
}
