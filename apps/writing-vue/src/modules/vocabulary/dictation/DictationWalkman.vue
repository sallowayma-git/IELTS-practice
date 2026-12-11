<template>
  <div class="walkman" data-dictation-prompt data-dictation-walkman>
    <button v-if="walkman.blocked" class="btn btn-primary" type="button" @click="walkman.start()">{{ t('dictation.click-to-play') }}</button>
    <template v-if="walkman.item">
      <p v-if="walkman.notice" class="field-help" role="status">{{ t(walkman.notice) }}</p>
      <p class="walkman__count">{{ position }} / {{ total }}</p>
      <p class="walkman__word" lang="en" v-bind="holdProps('word')">{{ show('word') ? walkman.item.term : HIDDEN_WORD }}</p>
      <p v-if="walkman.item.phonetic" class="walkman__phonetic" lang="en" v-bind="holdProps('phonetic')">{{ show('phonetic') ? walkman.item.phonetic : HIDDEN_TEXT }}</p>
      <p class="walkman__meaning" v-bind="holdProps('meaning')">{{ show('meaning') ? walkman.item.definition : HIDDEN_TEXT }}</p>
    </template>
    <div class="walkman__controls">
      <button class="btn btn-secondary btn-sm" type="button" :aria-label="t('dictation.walkman-previous')" @click="walkman.previous()">{{ t('dictation.walkman-previous') }}</button>
      <button class="btn btn-primary btn-sm" type="button" :aria-label="walkman.paused ? t('dictation.walkman-play') : t('dictation.walkman-pause')" @click="toggle">
        {{ walkman.paused ? t('dictation.walkman-play') : t('dictation.walkman-pause') }}
      </button>
      <button class="btn btn-secondary btn-sm" type="button" :aria-label="t('dictation.walkman-next')" @click="walkman.next()">{{ t('dictation.walkman-next') }}</button>
    </div>
  </div>
</template>

<script setup>
import { computed, onBeforeUnmount, onMounted, reactive, ref, watch } from 'vue'
import { t } from '../../../i18n/index.js'
import { distinctIds, setWalkIndex } from './dictationQueue.js'
import { createKeyRouter, isFormControl } from './practiceKeys.js'
import { useDictationSettings } from './dictationSettings.js'
import { HIDDEN_TEXT, HIDDEN_WORD } from './walkmanText.js'
import { useWalkman } from './useWalkman.js'

const props = defineProps({
  round: { type: Object, required: true },
  itemOf: { type: Function, required: true },
  player: { type: Object, required: true },
  active: { type: Boolean, default: true },
  blocked: { type: Boolean, default: false }
})
const emit = defineEmits(['commit'])
const { settings } = useDictationSettings()
const holding = ref(false)
const hovered = ref('')
const index = computed(() => props.round.walkIndex)
const items = computed(() => distinctIds(props.round).map(props.itemOf).filter(Boolean))
const walkman = reactive(useWalkman({
  queueItems: () => items.value, settings, player: props.player, index, active: () => props.active,
  setIndex: value => emit('commit', setWalkIndex(props.round, value))
}))
const total = computed(() => items.value.length)
const position = computed(() => Math.min(index.value, Math.max(total.value - 1, 0)) + 1)
const hides = { word: 'hideWord', phonetic: 'hideWord', meaning: 'hideMeaning' }

function show(part) {
  return !settings.value.walkman[hides[part]] || holding.value || hovered.value === part
}

function holdProps(part) {
  return {
    tabindex: 0,
    onMouseenter: () => { hovered.value = part },
    onMouseleave: () => { hovered.value = '' },
    onPointerdown: () => { hovered.value = part },
    onPointerup: () => { hovered.value = '' },
    onFocus: () => { hovered.value = part },
    onBlur: () => { hovered.value = '' }
  }
}

function toggle() {
  if (walkman.blocked || walkman.paused) walkman.start()
  else walkman.pause()
}

const router = createKeyRouter({ getShortcuts: () => settings.value.shortcuts, getGroup: () => 'walkman' })
const handlers = { walkmanNext: () => walkman.next(), walkmanPrevious: () => walkman.previous(), walkmanPause: toggle }

function route(action, event) {
  if (!action || !handlers[action]) return
  event.preventDefault()
  handlers[action]()
}

function onKeyDown(event) {
  if (!props.active || props.blocked || event.target?.closest?.('[role="dialog"]')) return
  if (event.key === ' ' && !isFormControl(event.target)) { holding.value = true; event.preventDefault(); return }
  route(router.onKeyDown(event), event)
}

function onKeyUp(event) {
  if (event.key === ' ') holding.value = false
  if (!props.active || props.blocked) return
  route(router.onKeyUp(event), event)
}

function onBlur() {
  holding.value = false
  router.reset()
}

watch(() => props.active, (active) => { if (!active) onBlur() })

onMounted(() => {
  window.addEventListener('keydown', onKeyDown)
  window.addEventListener('keyup', onKeyUp)
  window.addEventListener('blur', onBlur)
})
onBeforeUnmount(() => {
  window.removeEventListener('keydown', onKeyDown)
  window.removeEventListener('keyup', onKeyUp)
  window.removeEventListener('blur', onBlur)
})
</script>

<style scoped>
.walkman { display: grid; gap: var(--anth-space-4); justify-items: center; text-align: center; width: 100%; }
.walkman p { margin: 0; }
.walkman__count { color: var(--anth-ink-muted); }
.walkman__word { font-family: var(--anth-font-serif); font-size: 2.5rem; overflow-wrap: anywhere; }
.walkman__phonetic { color: var(--anth-ink-muted); }
.walkman__meaning { font-size: var(--anth-text-body-lg-size); max-width: 36rem; }
.walkman__controls { display: flex; gap: var(--anth-space-3); }
</style>
