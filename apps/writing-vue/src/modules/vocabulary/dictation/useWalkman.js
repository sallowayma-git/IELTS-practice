// Walkman: loop through the round's words, speaking each; records no answers.
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { t } from '../../../i18n/index.js'
import { APP_LOGO, APP_NAME } from '../../../config/branding.js'
import { hasSystemVoice } from './speechFallback.js'
import { repetitionClips } from './walkmanText.js'

export function useWalkman({ queueItems, settings, player, index, setIndex, active }) {
  const paused = ref(false)
  const blocked = ref(false)
  const notice = ref('')
  let epoch = 0
  let cancelWait = null
  let warnedAboutVoice = false
  const items = computed(() => queueItems())
  const item = computed(() => items.value[index.value] || null)

  function sleep(ms) {
    return new Promise(resolve => {
      const timer = setTimeout(() => {
        cancelWait = null
        resolve(true)
      }, ms)
      cancelWait = () => {
        clearTimeout(timer)
        cancelWait = null
        resolve(false)
      }
    })
  }

  async function playClip(clip, rate, mine) {
    if (mine !== epoch || !active()) return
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
    while (mine === epoch && active() && item.value) {
      if (warnIfSilent(item.value)) return pause()
      if (!(await playWord(item.value, mine))) return
      if (!(await sleep(settings.value.intervalSeconds * 1000))) return
      setIndex((index.value + 1) % items.value.length)
      await nextTick()
    }
  }

  function start() {
    if (!active()) return
    stop()
    paused.value = false
    blocked.value = false
    notice.value = notice.value === 'dictation.no-zh-voice' ? notice.value : ''
    const mine = epoch
    void nextTick(() => run(mine))
  }

  function stop() {
    epoch++
    cancelWait?.()
    player.stop()
  }

  function pause() {
    paused.value = true
    stop()
  }

  function move(delta) {
    if (!active()) return
    const total = items.value.length
    if (!total) return
    setIndex((index.value + delta + total) % total)
    if (!paused.value) start()
  }

  const next = () => move(1)
  const previous = () => move(-1)
  const toggle = () => (paused.value ? start() : pause())

  function begin() {
    if (!active()) return
    const needsGesture = typeof navigator !== 'undefined' && navigator.userActivation && !navigator.userActivation.hasBeenActive
    if (needsGesture) { blocked.value = true; paused.value = true; return }
    start()
  }

  function bindMediaSession() {
    const session = typeof navigator !== 'undefined' ? navigator.mediaSession : null
    if (!session) return
    const handlers = { play: start, pause: () => { if (active()) pause() }, nexttrack: next, previoustrack: previous }
    for (const [name, handler] of Object.entries(handlers)) {
      try { session.setActionHandler(name, handler) } catch { /* unsupported action */ }
    }
  }

  function describeTrack() {
    const session = typeof navigator !== 'undefined' ? navigator.mediaSession : null
    if (!session || !item.value || typeof MediaMetadata === 'undefined') return
    session.metadata = new MediaMetadata({
      title: item.value.term,
      artist: APP_NAME,
      album: t('dictation.mode-walkman'),
      artwork: [{ src: APP_LOGO, sizes: '128x128', type: 'image/png' }]
    })
  }

  watch(item, describeTrack, { immediate: true })
  watch(active, (visible) => {
    if (!visible) stop()
    else if (!paused.value) begin()
  }, { flush: 'post' })
  onMounted(begin)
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
