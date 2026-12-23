<template>
  <section class="listening-audio" data-listening-audio data-tour="listening-audio">
    <audio
      ref="audio"
      :key="audioUrl"
      v-if="audioUrl"
      class="listening-audio__element"
      preload="metadata"
      :src="audioUrl"
      :aria-label="t('listening.listening-recording')"
      @timeupdate="updateTime"
      @seeking="handleSeeking"
      @seeked="finishRestore"
      @loadedmetadata="readDuration"
      @durationchange="readDuration"
      @play="guardPlay"
      @playing="setPlaying(true); buffering = false"
      @emptied="resetRestore($event.target)"
      @ratechange="holdRate"
      @pause="setPlaying(false); buffering = false"
      @ended="finishPlayback"
      @waiting="buffering = true"
      @canplay="buffering = false; readDuration($event)"
      @volumechange="volume = audio.muted ? 0 : audio.volume"
      @error="playError = t('listening.could-not-load-the-recording-try'); buffering = false; ready = false; setPlaying(false)"
    ></audio>
    <button class="listening-audio__play" type="button" :disabled="blocked || !available || loading || Boolean(error) || (playOnce ? finished || !ready : resumeSeconds != null)"
      :aria-label="isPlaying ? t('listening.pause-recording') : t('listening.play-recording')" :title="isPlaying ? t('listening.pause-recording') : t('listening.play-recording')" @click="togglePlayback">
      <span aria-hidden="true">{{ isPlaying ? 'Ⅱ' : '▶' }}</span>
    </button>
    <span class="listening-audio__time">{{ formatTime(position) }} <span>/ {{ formatTime(duration) }}</span></span>
    <input class="listening-audio__seek" type="range" min="0" :max="duration || 1" step="0.1" :value="position"
      :disabled="blocked || playOnce || !available || !duration || loading || resumeSeconds != null" :aria-label="t('listening.recording-progress')" :aria-valuetext="`${formatTime(position)} / ${formatTime(duration)}`"
      @input="!external && seek($event)" @change="external?.seek(Number($event.target.value))">
    <label class="listening-audio__volume">{{ t('listening.volume') }}
      <input type="range" min="0" max="1" step="0.05" :value="external?.state?.volume ?? volume"
        :disabled="blocked || (external ? !external.state : !audioUrl)" :aria-label="t('listening.volume')"
        @input="!external && setVolume($event)" @change="external?.volume(Number($event.target.value))">
    </label>
    <p v-if="playOnce" class="listening-audio__status" role="status" data-listening-play-once>{{ catchingUp ? t('listening.recording-catching-up') : finished ? t('listening.recording-finished-once') : t('listening.recording-plays-once') }}</p>
    <p v-if="loading || buffering || external?.state?.buffering" class="listening-audio__status" role="status">{{ loading ? t('listening.loading-recording') : t('listening.buffering') }}</p>
    <p v-if="error || playError" class="listening-audio__error" role="alert">{{ error || playError }}</p>
    <p v-else-if="!available && !loading" class="listening-audio__status">{{ t('listening.no-recording-available') }}</p>
    <button
      v-if="(error || playError) && !loading" :disabled="blocked"
      class="btn btn-secondary btn-sm"
      type="button"
      @click="retryAudio"
    >{{ t('reading.retry-loading') }}</button>
  </section>
</template>

<script setup>
import { t } from '../../../i18n/index.js'
import { computed, onBeforeUnmount, onMounted, ref, watch } from 'vue'

const props = defineProps({
  audioUrl: { type: String, default: '' },
  sourcePlayback: { type: Object, default: null },
  loading: { type: Boolean, default: false },
  blocked: { type: Boolean, default: false },
  error: { type: String, default: '' },
  resumeSeconds: { type: Number, default: null },
  durationSeconds: { type: Number, default: 0 },
  // Exam playback: pause and continue only. `resumeSeconds` and `sourcePlayback` are ignored.
  playOnce: { type: Boolean, default: false },
  // How far the recording had been heard when it was last saved.
  startAtMs: { type: Number, default: 0 },
  // Names the recording. A new URL for the same key (an expired link) keeps what was heard.
  trackKey: { type: String, default: '' }
})

const emit = defineEmits(['retry', 'timeupdate', 'playing-change', 'position-restored', 'user-seek', 'progress'])
const audio = ref(null)
const playError = ref('')
const playing = ref(false)
const buffering = ref(false)
const currentTime = ref(0)
const mediaDuration = ref(0)
const volume = ref(1)
const external = computed(() => props.playOnce ? null : props.sourcePlayback)
const available = computed(() => Boolean(external.value || props.audioUrl))
// Under playOnce: `heard` only grows, `ready` means the element sits at `heard`.
const heard = ref(props.playOnce ? startSeconds() : 0)
const finished = ref(false)
const ready = ref(false)
// A source that cannot seek is run silently up to `heard` instead.
const catchingUp = ref(false)
const position = computed(() => props.playOnce ? heard.value
  : external.value?.state?.currentTime ?? props.resumeSeconds ?? currentTime.value)
const isPlaying = computed(() => external.value?.state?.playing ?? playing.value)
const duration = computed(() => external.value?.state?.duration || mediaDuration.value || props.durationSeconds || 0)
let clip = null
let stopTimer = null
let heardKey = props.trackKey
let reportedSeconds = heard.value
let lastReport = ''
let holdingMediaKeys = false
let restoring = false

function formatTime(value) {
  const seconds = Math.max(0, Math.floor(Number(value) || 0))
  return `${Math.floor(seconds / 60)}:${String(seconds % 60).padStart(2, '0')}`
}
function setPlaying(value) {
  playing.value = value
  emit('playing-change', value)
  if (!value) report(true)
}
function readDuration(event) {
  const player = audio.value
  if (!player || (event && event.target !== player)) return
  const value = player.duration
  mediaDuration.value = Number.isFinite(value) ? value : 0
  if (props.playOnce) return restoreHeard(player)
  if (props.loading || props.resumeSeconds == null || player.readyState < 1 || !mediaDuration.value) return
  const restored = Math.min(mediaDuration.value, Math.max(0, props.resumeSeconds))
  try {
    player.pause()
    player.currentTime = restored
    currentTime.value = restored
    emit('position-restored', restored)
  } catch {
    // Another metadata/canplay event can finish a seek rejected during load.
  }
}
function pauseAtCurrentPosition() {
  const player = audio.value
  clearClip()
  player?.pause()
  if (props.playOnce) {
    // The final timeupdate can be queued after the draft has already been sent.
    if (ready.value && player && !player.seeking && !catchingUp.value && !finished.value) {
      heard.value = Math.max(heard.value, player.currentTime)
    }
    report(true)
    return heard.value
  }
  return props.resumeSeconds ?? player?.currentTime ?? currentTime.value
}
function setVolume(event) {
  if (!audio.value) return
  audio.value.muted = restoring || catchingUp.value
  audio.value.volume = Number(event.target.value)
}
function seek(event) {
  if (props.blocked || props.playOnce || !audio.value || !duration.value) return
  clearClip()
  audio.value.currentTime = Number(event.target.value)
  updateTime()
  emit('user-seek')
}
function retryAudio() {
  if (props.blocked) return
  clearClip()
  playError.value = ''
  buffering.value = false
  resetRestore(audio.value)
  emit('retry', position.value)
  audio.value?.load()
}
async function togglePlayback() {
  if (props.blocked) return
  if (external.value) return external.value.toggle()
  const player = audio.value
  if (!player || (props.playOnce && (finished.value || !ready.value))) return
  clearClip()
  playError.value = ''
  if (!player.paused) {
    player.pause()
    return
  }
  const url = props.audioUrl
  try {
    await player.play()
  } catch {
    if (url === props.audioUrl) playError.value = t('listening.could-not-play-the-recording-try')
  }
}
function clearClip() {
  clip = null
  clearTimeout(stopTimer)
  stopTimer = null
}
function stopSegment() {
  if (!clip) return
  clearClip()
  audio.value?.pause()
}
function finishPlayback(event) {
  if (event.target !== audio.value) return
  setPlaying(false)
  clearClip()
  if (!props.playOnce || !ready.value || finished.value) return
  // A stream cut short can end early; that is a failure to retry, not a finished recording.
  if (mediaDuration.value && audio.value.currentTime < mediaDuration.value - 1) {
    playError.value = t('listening.could-not-load-the-recording-try')
    ready.value = false
    return
  }
  markFinished(mediaDuration.value || audio.value.currentTime)
}
function updateTime(event) {
  const player = audio.value
  if (!player || (event && event.target !== player)) return
  if (props.playOnce && !ready.value) return
  currentTime.value = player.currentTime
  if (props.playOnce) advanceHeard(player)
  emit('timeupdate', player.currentTime)
  if (clip && player.currentTime >= clip.end) {
    player.pause()
    clearClip()
  }
}
function handleSeeking() {
  if (props.playOnce) {
    if (ready.value) keepForward(audio.value)
    return
  }
  if (clip && (audio.value.currentTime < clip.start - 0.2 || audio.value.currentTime > clip.end)) clearClip()
}
async function playSegment(start, end, expectedUrl = props.audioUrl) {
  const player = audio.value
  if (props.blocked || props.playOnce || !player || !expectedUrl || expectedUrl !== props.audioUrl || player.getAttribute('src') !== expectedUrl
    || !Number.isFinite(start) || !Number.isFinite(end) || start < 0 || end <= start) return false
  if (Number.isFinite(player.duration) && end > player.duration + 0.5) {
    playError.value = t('listening.the-evidence-time-is-outside-the')
    return false
  }
  clearClip()
  playError.value = ''
  const segment = { start, end }
  clip = segment
  try {
    player.currentTime = start
    await player.play()
    if (clip !== segment || player !== audio.value || expectedUrl !== props.audioUrl) return false
    const check = () => {
      updateTime()
      if (clip) stopTimer = setTimeout(check, 40)
    }
    check()
    return true
  } catch {
    if (clip !== segment) return false
    clearClip()
    playError.value = t('listening.wait-for-the-recording-to-load')
    return false
  }
}
function startSeconds() {
  return Math.max(0, (Number(props.startAtMs) || 0) / 1000)
}
function report(immediate) {
  if (!props.playOnce) return
  const audioPositionMs = Math.min(86_400_000, Math.round(heard.value * 1000))
  const stamp = `${heardKey}:${audioPositionMs}:${finished.value}:${immediate}`
  if (stamp === lastReport) return
  lastReport = stamp
  reportedSeconds = heard.value
  emit('progress', { audioPositionMs, ended: finished.value, immediate, trackKey: heardKey })
}
function markFinished(seconds) {
  finished.value = true
  heard.value = seconds
  report(true)
}
// Put a freshly loaded element where the learner left off; it must not start from zero.
function restoreHeard(player) {
  if (props.loading || player.readyState < 1 || restoring) return
  const total = mediaDuration.value
  const spent = finished.value || Boolean(total && heard.value >= total - 0.5)
  // The duration may only arrive after the restore; a paused element must still learn it is spent.
  if (ready.value && (finished.value || !spent || !player.paused)) return
  player.pause()
  if (spent) return markFinished(total || heard.value)
  keepForward(player)
}

// A non-empty range can still start after the saved position.
function canSeek(player, seconds) {
  const ranges = player.seekable
  for (let i = 0; i < ranges?.length; i++) {
    if (ranges.start(i) <= seconds && seconds <= ranges.end(i)) return true
  }
  return false
}

// A seek can be ignored or complete at a different time. Keep the element
// silent until its actual position reaches the checkpoint.
function keepForward(player) {
  if (catchingUp.value || restoring || finished.value) return
  if (player.currentTime === heard.value && !player.seeking) {
    ready.value = true
    return
  }
  ready.value = false
  restoring = true
  player.muted = true
  if (canSeek(player, heard.value)) {
    try {
      player.currentTime = heard.value
      if (player.seeking) return
    } catch { /* A failed seek can still be caught up silently. */ }
  }
  finishRestore()
}

function finishRestore(event) {
  const player = audio.value
  if (!player || (event && event.target !== player) || !restoring || player.seeking) return
  restoring = false
  if (player.currentTime > heard.value + 0.5) {
    player.pause()
    playError.value = t('listening.could-not-load-the-recording-try')
    return
  }
  catchingUp.value = player.currentTime < heard.value
  player.muted = catchingUp.value
  if (catchingUp.value) {
    try { player.playbackRate = 16 } catch { /* Keep muted at the supported rate. */ }
  }
  ready.value = true
}

function resetRestore(player) {
  if (player !== audio.value) return
  ready.value = false
  restoring = false
  if (player && props.playOnce) {
    player.pause()
    endCatchUp(player)
  }
}

function endCatchUp(player) {
  catchingUp.value = false
  player.playbackRate = 1
  player.muted = false
}
function advanceHeard(player) {
  if (finished.value || player.seeking) return
  if (catchingUp.value) {
    if (player.currentTime >= heard.value) endCatchUp(player)
    return
  }
  if (player.currentTime < heard.value) return keepForward(player)
  heard.value = Math.max(heard.value, player.currentTime)
  if (heard.value - reportedSeconds >= 2) report(false)
}
function guardPlay(event) {
  if (event.target === audio.value && (props.blocked || (props.playOnce && (finished.value || !ready.value)))) event.target.pause()
}
function holdRate(event) {
  if (props.playOnce && !catchingUp.value && event.target.playbackRate !== 1) event.target.playbackRate = 1
}
function holdMediaKeys(hold) {
  const session = typeof navigator === 'undefined' ? null : navigator.mediaSession
  if (!session || hold === holdingMediaKeys) return
  holdingMediaKeys = hold
  for (const action of ['seekbackward', 'seekforward', 'seekto', 'previoustrack', 'nexttrack', 'stop']) {
    try { session.setActionHandler(action, hold ? () => {} : null) } catch { /* unsupported action */ }
  }
}
function reportNow() {
  report(true)
}
function reportWhenHidden() {
  if (document.visibilityState === 'hidden') report(true)
}
watch(() => props.audioUrl, () => {
  clearClip()
  playError.value = ''
  currentTime.value = 0
  mediaDuration.value = 0
  buffering.value = false
  setPlaying(false)
  resetRestore(audio.value)
  if (!props.playOnce) emit('timeupdate', 0)
})
watch(() => props.blocked, blocked => { if (blocked) pauseAtCurrentPosition() }, { flush: 'sync' })
watch(() => props.loading, loading => { if (!loading) readDuration() }, { flush: 'post' })
watch(() => [props.playOnce, props.trackKey, props.startAtMs], ([once, key], [wasOnce, oldKey]) => {
  holdMediaKeys(once)
  if (!once) return
  if (!wasOnce || key !== oldKey) {
    heardKey = key
    heard.value = reportedSeconds = startSeconds()
    finished.value = false
  } else if (startSeconds() > heard.value + 1) {
    // A draft that arrived late may only move the position forward.
    heard.value = reportedSeconds = startSeconds()
  } else return
  resetRestore(audio.value)
  readDuration()
}, { flush: 'post' })
onMounted(() => {
  holdMediaKeys(props.playOnce)
  document.addEventListener('visibilitychange', reportWhenHidden)
  window.addEventListener('pagehide', reportNow)
  window.addEventListener('beforeunload', reportNow)
})
onBeforeUnmount(() => {
  clearClip()
  audio.value?.pause()
  report(true)
  holdMediaKeys(false)
  document.removeEventListener('visibilitychange', reportWhenHidden)
  window.removeEventListener('pagehide', reportNow)
  window.removeEventListener('beforeunload', reportNow)
})
defineExpose({ playSegment, stopSegment, pauseAtCurrentPosition })
</script>
