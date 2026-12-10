// Walkman: loop through the round's words, speaking each; records no answers.
import { computed, onBeforeUnmount, ref, watch } from 'vue'
import { t } from '../../../i18n/index.js'
import { hasSystemVoice } from './speechFallback.js'
import { repetitionClips } from './walkmanText.js'

export function useWalkman({ queueItems, settings, player, index, setIndex }) {
  const paused = ref(false)
  const blocked = ref(false)
  const notice = ref('')
  let epoch = 0
  let warnedAboutVoice = false
  const items = computed(() => queueItems())
  const item = computed(() => items.value[index.value] || null)

  const sleep = (ms) => {
    const mine = epoch
    return new Promise(resolve => setTimeout(() => resolve(mine === epoch), ms))
  }

  async function playClip(clip, rate, mine) {
    if (mine !== epoch) return
    try {
      if (clip.kind === 'word') await player.playOnce(clip.text)
      else await player.speakText(clip.text, clip.kind === 'meaning' ? 'zh-CN' : 'en-US', rate)
    } catch {
      // A failed clip moves on to the next stage.
    }
  }

  async function playRepetition(word, mine) {
    const rate = settings.value.playbackRate || 1
    for (const clip of repetitionClips(word, settings.value.walkman)) {
      if (mine !== epoch) return false
      await playClip(clip, rate, mine)
    }
    return mine === epoch
  }

  async function playWord(word, mine) {
    const { repetitions, intervalSeconds } = settings.value
    for (let n = 0; repetitions === 0 || n < repetitions; n++) {
      if (n > 0 && !(await sleep(intervalSeconds * 1000))) return false
      if (!(await playRepetition(word, mine))) return false
    }
    return true
  }

  function warnIfSilent(word) {
    const clips = repetitionClips(word, settings.value.walkman)
    if (!clips.some(clip => clip.text)) {
      notice.value = 'dictation.walkman-nothing'
      return true
    }
    if (!warnedAboutVoice && clips.some(clip => clip.kind === 'meaning') && !hasSystemVoice('zh-CN')) {
      warnedAboutVoice = true
      notice.value = 'dictation.no-zh-voice'
    }
    return false
  }

  async function run(mine) {
    while (mine === epoch && item.value) {
      if (warnIfSilent(item.value)) return pause()
      if (!(await playWord(item.value, mine))) return
      if (!(await sleep(settings.value.intervalSeconds * 1000))) return
      setIndex((index.value + 1) % items.value.length)
    }
  }

  function start() {
    epoch++
    paused.value = false
    blocked.value = false
    notice.value = notice.value === 'dictation.no-zh-voice' ? notice.value : ''
    void run(epoch)
  }

  function stop() {
    epoch++
    player.stop()
  }

  function pause() {
    paused.value = true
    stop()
  }

  function move(delta) {
    const total = items.value.length
    if (!total) return
    setIndex((index.value + delta + total) % total)
    if (!paused.value) start()
  }

  const next = () => move(1)
  const previous = () => move(-1)
  const toggle = () => (paused.value ? start() : pause())

  function begin() {
    const needsGesture = typeof navigator !== 'undefined' && navigator.userActivation && !navigator.userActivation.hasBeenActive
    if (needsGesture) { blocked.value = true; paused.value = true; return }
    start()
  }

  function bindMediaSession() {
    const session = typeof navigator !== 'undefined' ? navigator.mediaSession : null
    if (!session) return
    const handlers = { play: start, pause, nexttrack: next, previoustrack: previous }
    for (const [name, handler] of Object.entries(handlers)) {
      try { session.setActionHandler(name, handler) } catch { /* unsupported action */ }
    }
  }

  function describeTrack() {
    const session = typeof navigator !== 'undefined' ? navigator.mediaSession : null
    if (!session || !item.value || typeof MediaMetadata === 'undefined') return
    session.metadata = new MediaMetadata({ title: item.value.term, artist: 'IELTS Atlas', album: t('dictation.mode-walkman') })
  }

  watch(item, describeTrack, { immediate: true })
  bindMediaSession()
  onBeforeUnmount(() => {
    stop()
    const session = typeof navigator !== 'undefined' ? navigator.mediaSession : null
    for (const name of ['play', 'pause', 'nexttrack', 'previoustrack']) {
      try { session?.setActionHandler(name, null) } catch { /* unsupported action */ }
    }
    if (session) session.metadata = null
  })

  return { item, paused, blocked, notice, begin, start, stop, pause, toggle, next, previous }
}
