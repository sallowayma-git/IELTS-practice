<template>
  <button v-if="available" class="btn btn-ghost btn-sm" type="button" :aria-label="`朗读 ${term}`" @click="speak()">
    发音
  </button>
  <span v-if="error" class="field-help" role="status">{{ error }}</span>
</template>

<script>
let activeSpeech = null
</script>

<script setup>
import { onBeforeUnmount, onMounted, ref, watch } from 'vue'

const props = defineProps({
  term: { type: String, required: true },
  autoplay: { type: Boolean, default: false }
})
const available = typeof window !== 'undefined' && Boolean(window.speechSynthesis)
  && typeof window.SpeechSynthesisUtterance === 'function'
const error = ref('')
let utterance = null
let playedTerm = ''
watch(() => props.term, () => { error.value = '' })

function autoplayCurrent() {
  if (props.autoplay && props.term !== playedTerm && speak(false)) playedTerm = props.term
}

onMounted(autoplayCurrent)
watch(() => [props.autoplay, props.term], autoplayCurrent)
watch(() => props.autoplay, enabled => {
  if (!enabled) stop()
})
onBeforeUnmount(stop)

function stop() {
  if (utterance && activeSpeech === utterance) {
    activeSpeech = null
    window.speechSynthesis.cancel()
  }
}

function speak(reportError = true) {
  if (!available || !props.term) return false
  error.value = ''
  const request = new window.SpeechSynthesisUtterance(props.term)
  request.lang = 'en-US'
  request.rate = 0.9
  request.onend = () => { if (activeSpeech === request) activeSpeech = null }
  request.onerror = ({ error: reason }) => {
    if (activeSpeech === request) activeSpeech = null
    if (utterance !== request) return
    if (reason === 'not-allowed') playedTerm = ''
    if (reportError && !['canceled', 'interrupted'].includes(reason)) error.value = '系统英语语音暂不可用。'
  }
  try {
    window.speechSynthesis.cancel()
    activeSpeech = utterance = request
    window.speechSynthesis.speak(request)
    return true
  } catch {
    if (activeSpeech === request) activeSpeech = null
    if (reportError) error.value = '系统英语语音暂不可用。'
    return false
  }
}
</script>
