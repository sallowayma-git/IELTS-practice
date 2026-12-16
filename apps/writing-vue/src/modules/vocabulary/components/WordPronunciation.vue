<template>
  <button class="btn btn-ghost btn-sm" type="button"
    :aria-label="blind ? t('vocabulary.play-word-audio') : t('vocabulary.play', { p0: term })"
    @click="speak">
    {{ blind ? t('vocabulary.play-word-audio') : t('vocabulary.pronounce') }}
  </button>
  <span v-if="unavailable" class="field-help" role="status">{{ t('vocabulary.pronunciation-unavailable') }}</span>
</template>

<script setup>
import { onBeforeUnmount, onDeactivated, onMounted, ref, watch } from 'vue'
import { t } from '../../../i18n/index.js'
import { createWordPlayer } from '../dictation/dictationAudio.js'
import { useDictationSettings } from '../dictation/dictationSettings.js'

const props = defineProps({
  term: { type: String, required: true },
  autoplay: Boolean,
  blind: Boolean
})
const { settings } = useDictationSettings()
const unavailable = ref(false)
let player

function speak() {
  if (!props.term.trim()) return
  unavailable.value = false
  player ??= createWordPlayer(() => settings.value)
  player.onUnavailable = () => { unavailable.value = true }
  void player.playOnce(props.term)
}

function stop() {
  player?.stop()
  unavailable.value = false
}

function autoplayCurrent() {
  stop()
  if (props.autoplay) speak()
}

onMounted(autoplayCurrent)
watch(() => [props.term, props.autoplay], autoplayCurrent)
onBeforeUnmount(stop)
onDeactivated(stop)
</script>
