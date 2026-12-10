<template>
  <button v-if="available || (blind && AudioContext)" class="btn btn-ghost btn-sm" type="button" :aria-label="blind ? t('vocabulary.play-word-audio') : t('vocabulary.play', { p0: (term) })" @click="speak()">
    {{ blind ? t('vocabulary.play-word-audio') : t('vocabulary.pronounce') }}
  </button>
  <span v-else-if="blind" class="field-help" role="status">{{ t('vocabulary.system-speech-is-unavailable-you-can-skip') }}</span>
  <span v-if="error" class="field-help" role="status">{{ error }}</span>
</template>

<script>
let activeSpeech = null
let activeLocalAudio = null
</script>

<script setup>
import { t } from '../../../i18n/index.js'
import { onBeforeUnmount, onDeactivated, onMounted, ref, watch } from 'vue'
import { loadVocabDictationWordAudio } from '@/api/vocab-dictation-repository.js'

const props = defineProps({
  term: { type: String, required: true },
  autoplay: { type: Boolean, default: false },
  blind: { type: Boolean, default: false }
})
const available = typeof window !== 'undefined' && Boolean(window.speechSynthesis)
  && typeof window.SpeechSynthesisUtterance === 'function'
const AudioContext = typeof window !== 'undefined' && window.AudioContext
const noLocalVoice = t('vocabulary.local-english-speech-is-unavailable-retry-or')
const error = ref('')
let utterance = null
let localAudio = null
let playedTerm = ''
watch(() => props.term, () => {
  if (props.blind) stop()
  error.value = ''
})

function autoplayCurrent() {
  if (props.autoplay && props.term !== playedTerm && speak(false)) playedTerm = props.term
}

onMounted(() => {
  if (props.blind && available) window.speechSynthesis.getVoices?.()
  autoplayCurrent()
})
watch(() => [props.autoplay, props.term], autoplayCurrent)
watch(() => props.autoplay, enabled => {
  if (!enabled) stop()
})
onBeforeUnmount(stop)
onDeactivated(stop)

function stop() {
  localAudio?.cancel()
  if (utterance && activeSpeech === utterance) {
    activeSpeech = null
    window.speechSynthesis.cancel()
  }
  utterance = null
}

function speakNative(reportError) {
  if (!AudioContext) {
    if (reportError) error.value = noLocalVoice
    return false
  }
  let context
  try {
    context = new AudioContext()
  } catch {
    if (reportError) error.value = noLocalVoice
    return false
  }
  let source
  let playing = false
  const request = {
    cancel() {
      if (localAudio !== request) return
      localAudio = null
      if (activeLocalAudio === request) activeLocalAudio = null
      if (source) {
        source.onended = null
        if (playing && context.state !== 'closed') source.stop()
        source.disconnect()
      }
      if (context.state !== 'closed') void context.close().catch(() => {})
    }
  }
  localAudio = activeLocalAudio = request
  // Resume within the click before waiting for the native audio.
  void Promise.all([context.resume(), loadVocabDictationWordAudio(props.term)])
    .then(async ([, encoded]) => {
      if (localAudio !== request) return
      if (!encoded) throw new Error(noLocalVoice)
      const wav = Uint8Array.from(atob(encoded), char => char.charCodeAt(0))
      const buffer = await context.decodeAudioData(wav.buffer)
      if (localAudio !== request) return
      source = context.createBufferSource()
      source.buffer = buffer
      source.connect(context.destination)
      source.onended = () => {
        playing = false
        request.cancel()
      }
      source.start()
      playing = true
    })
    .catch(() => {
      if (localAudio !== request) return
      request.cancel()
      if (reportError) error.value = noLocalVoice
    })
  return true
}

function speak(reportError = true) {
  if ((!available && !props.blind) || !props.term) return false
  error.value = ''
  activeLocalAudio?.cancel()
  const localEnglish = props.blind && available
    ? (window.speechSynthesis.getVoices?.() || []).filter(voice => voice.localService === true && /^en(?:-|$)/i.test(voice.lang))
    : []
  const english = localEnglish.find(voice => /^en-US$/i.test(voice.lang)) || localEnglish[0]
  if (props.blind && !english) {
    if (activeSpeech) {
      activeSpeech = null
      window.speechSynthesis.cancel()
    }
    return speakNative(reportError)
  }
  const request = new window.SpeechSynthesisUtterance(props.term)
  request.lang = english?.lang || 'en-US'
  if (english) request.voice = english
  request.rate = 0.9
  request.onend = () => { if (activeSpeech === request) activeSpeech = null }
  request.onerror = ({ error: reason }) => {
    if (activeSpeech !== request) return
    activeSpeech = null
    if (reason === 'not-allowed') playedTerm = ''
    if (reportError && !['canceled', 'interrupted'].includes(reason)) error.value = t('vocabulary.system-english-speech-is-unavailable')
  }
  try {
    activeSpeech = null
    window.speechSynthesis.cancel()
    activeSpeech = utterance = request
    window.speechSynthesis.speak(request)
    return true
  } catch {
    if (activeSpeech === request) activeSpeech = null
    if (reportError) error.value = t('vocabulary.system-english-speech-is-unavailable')
    return false
  }
}
</script>
