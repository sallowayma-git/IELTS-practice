<template>
  <div class="word-recording">
    <button class="btn btn-secondary" :disabled="requesting || !supported" @click="toggle">
      {{ t(recording ? 'vocabulary.stop-recording' : 'vocabulary.start-recording') }}
    </button>
    <audio v-if="url" :src="url" :aria-label="t('vocabulary.recording-playback')" controls />
    <p v-if="error" class="inline-message inline-message-error" role="alert">{{ t(error) }}</p>
    <p v-else-if="!supported" role="status">{{ t('vocabulary.recording-unavailable') }}</p>
    <p v-else class="section-meta">{{ t('vocabulary.compare-pronunciation') }}</p>
  </div>
</template>

<script setup>
import { onBeforeUnmount, ref } from 'vue'
import { t } from '@/i18n/index.js'

const emit = defineEmits(['recording-start'])
const supported = typeof globalThis.MediaRecorder === 'function' && Boolean(globalThis.navigator?.mediaDevices?.getUserMedia)
const recording = ref(false)
const requesting = ref(false)
const error = ref('')
const url = ref('')
let recorder = null
let timer
let alive = true

function releaseUrl() {
  if (url.value) URL.revokeObjectURL(url.value)
  url.value = ''
}

function stop() {
  clearTimeout(timer)
  if (recorder?.state === 'recording') recorder.stop()
  recorder?.stream.getTracks().forEach(track => track.stop())
  recording.value = false
}

async function toggle() {
  if (recording.value) return stop()
  requesting.value = true
  error.value = ''
  let stream
  try {
    stream = await navigator.mediaDevices.getUserMedia({ audio: true })
    if (!alive) {
      stream.getTracks().forEach(track => track.stop())
      return
    }
    const capture = new MediaRecorder(stream)
    const chunks = []
    capture.ondataavailable = ({ data }) => { if (data.size) chunks.push(data) }
    capture.onstop = () => {
      if (!alive || recorder !== capture || !chunks.length) return
      releaseUrl()
      url.value = URL.createObjectURL(new Blob(chunks, { type: capture.mimeType }))
      recording.value = false
    }
    capture.onerror = () => {
      if (!alive || recorder !== capture) return
      error.value = 'vocabulary.recording-failed'
      stop()
    }
    emit('recording-start')
    capture.start()
    recorder = capture
    recording.value = true
    timer = setTimeout(stop, 15000)
  } catch {
    stream?.getTracks().forEach(track => track.stop())
    if (alive) error.value = 'vocabulary.recording-failed'
  } finally {
    requesting.value = false
  }
}

onBeforeUnmount(() => {
  alive = false
  stop()
  releaseUrl()
})
</script>

<style scoped>
.word-recording { display: grid; gap: var(--anth-space-2); justify-items: center; }
.word-recording audio { max-width: 100%; }
</style>
