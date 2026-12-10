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
      @loadedmetadata="readDuration"
      @durationchange="readDuration"
      @playing="setPlaying(true); buffering = false"
      @pause="setPlaying(false); buffering = false"
      @ended="finishPlayback"
      @waiting="buffering = true"
      @canplay="buffering = false; readDuration($event)"
      @volumechange="volume = audio.muted ? 0 : audio.volume"
      @error="playError = t('listening.could-not-load-the-recording-try'); buffering = false; setPlaying(false)"
    ></audio>
    <button class="listening-audio__play" type="button" :disabled="!available || loading || Boolean(error) || resumeSeconds != null"
      :aria-label="isPlaying ? t('listening.pause-recording') : t('listening.play-recording')" :title="isPlaying ? t('listening.pause-recording') : t('listening.play-recording')" @click="togglePlayback">
      <span aria-hidden="true">{{ isPlaying ? 'Ⅱ' : '▶' }}</span>
    </button>
    <span class="listening-audio__time">{{ formatTime(position) }} <span>/ {{ formatTime(duration) }}</span></span>
    <input class="listening-audio__seek" type="range" min="0" :max="duration || 1" step="0.1" :value="position"
      :disabled="!available || !duration || loading || resumeSeconds != null" :aria-label="t('listening.recording-progress')" :aria-valuetext="`${formatTime(position)} / ${formatTime(duration)}`"
      @input="!sourcePlayback && seek($event)" @change="sourcePlayback?.seek(Number($event.target.value))">
    <label class="listening-audio__volume">{{ t('listening.volume') }}
      <input type="range" min="0" max="1" step="0.05" :value="sourcePlayback?.state?.volume ?? volume"
        :disabled="sourcePlayback ? !sourcePlayback.state : !audioUrl" :aria-label="t('listening.volume')"
        @input="!sourcePlayback && setVolume($event)" @change="sourcePlayback?.volume(Number($event.target.value))">
    </label>
    <p v-if="loading || buffering || sourcePlayback?.state?.buffering" class="listening-audio__status" role="status">{{ loading ? t('listening.loading-recording') : t('listening.buffering') }}</p>
    <p v-if="error || playError" class="listening-audio__error" role="alert">{{ error || playError }}</p>
    <p v-else-if="!available && !loading" class="listening-audio__status">{{ t('listening.no-recording-available') }}</p>
    <button
      v-if="(error || playError) && !loading"
      class="btn btn-secondary btn-sm"
      type="button"
      @click="retryAudio"
    >{{ t('reading.retry-loading') }}</button>
  </section>
</template>

<script setup>
import { t } from '../../../i18n/index.js'
import { computed, onBeforeUnmount, ref, watch } from 'vue'

const props = defineProps({
  audioUrl: { type: String, default: '' },
  sourcePlayback: { type: Object, default: null },
  loading: { type: Boolean, default: false },
  error: { type: String, default: '' },
  resumeSeconds: { type: Number, default: null },
  durationSeconds: { type: Number, default: 0 }
})

const emit = defineEmits(['retry', 'timeupdate', 'playing-change', 'position-restored', 'user-seek'])
const audio = ref(null)
const playError = ref('')
const playing = ref(false)
const buffering = ref(false)
const currentTime = ref(0)
const mediaDuration = ref(0)
const volume = ref(1)
const available = computed(() => Boolean(props.sourcePlayback || props.audioUrl))
const position = computed(() => props.sourcePlayback?.state?.currentTime ?? props.resumeSeconds ?? currentTime.value)
const isPlaying = computed(() => props.sourcePlayback?.state?.playing ?? playing.value)
const duration = computed(() => props.sourcePlayback?.state?.duration || mediaDuration.value || props.durationSeconds || 0)
let clip = null
let stopTimer = null

function formatTime(value) {
  const seconds = Math.max(0, Math.floor(Number(value) || 0))
  return `${Math.floor(seconds / 60)}:${String(seconds % 60).padStart(2, '0')}`
}
function setPlaying(value) {
  playing.value = value
  emit('playing-change', value)
}
function readDuration(event) {
  const player = audio.value
  if (!player || (event && event.target !== player)) return
  const value = player.duration
  mediaDuration.value = Number.isFinite(value) ? value : 0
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
  return props.resumeSeconds ?? player?.currentTime ?? currentTime.value
}
function setVolume(event) {
  if (!audio.value) return
  audio.value.muted = false
  audio.value.volume = Number(event.target.value)
}
function seek(event) {
  if (!audio.value || !duration.value) return
  clearClip()
  audio.value.currentTime = Number(event.target.value)
  updateTime()
  emit('user-seek')
}
function retryAudio() {
  clearClip()
  playError.value = ''
  buffering.value = false
  emit('retry', position.value)
  audio.value?.load()
}
async function togglePlayback() {
  if (props.sourcePlayback) return props.sourcePlayback.toggle()
  const player = audio.value
  if (!player) return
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
}
function updateTime(event) {
  const player = audio.value
  if (!player || (event && event.target !== player)) return
  currentTime.value = player.currentTime
  emit('timeupdate', player.currentTime)
  if (clip && player.currentTime >= clip.end) {
    player.pause()
    clearClip()
  }
}
function handleSeeking() {
  if (clip && (audio.value.currentTime < clip.start - 0.2 || audio.value.currentTime > clip.end)) clearClip()
}
async function playSegment(start, end, expectedUrl = props.audioUrl) {
  const player = audio.value
  if (!player || !expectedUrl || expectedUrl !== props.audioUrl || player.getAttribute('src') !== expectedUrl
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
watch(() => props.audioUrl, () => {
  clearClip()
  playError.value = ''
  currentTime.value = 0
  mediaDuration.value = 0
  buffering.value = false
  setPlaying(false)
  emit('timeupdate', 0)
})
watch(() => props.loading, loading => { if (!loading) readDuration() }, { flush: 'post' })
onBeforeUnmount(clearClip)
defineExpose({ playSegment, stopSegment, pauseAtCurrentPosition })
</script>
