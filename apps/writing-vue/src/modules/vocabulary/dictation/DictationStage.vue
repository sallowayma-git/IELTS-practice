<template>
  <section class="stage" :class="{ 'stage--large': settings.largeFont }" data-dictation-stage @pointerdown="unlockDictationAudio">
    <header class="stage__head">
      <button class="btn btn-ghost btn-sm" type="button" :aria-label="t('dictation.back')" @click="$emit('back')">{{ t('dictation.back') }}</button>
      <h3 class="stage__title">{{ round.poolLabel }}</h3>
      <DictationModeMenu :mode="baseMode" @select="setMode" />
      <button v-if="baseMode === 'dictation' || baseMode === 'smart'" class="btn btn-ghost btn-sm" type="button"
        :aria-pressed="rhythm" @click="rhythm = !rhythm">{{ t('vocabulary.rhythm-dictation') }}</button>
      <button class="btn btn-ghost btn-sm" type="button" :aria-label="t('dictation.word-list')" @click="$emit('toggle-word-list')">{{ t('dictation.word-list') }}</button>
      <button class="btn btn-ghost btn-sm" type="button" :aria-label="t('dictation.settings')" @click="$emit('open-settings')">{{ t('dictation.settings') }}</button>
    </header>

    <DictationSummary
      v-if="engine.finished" :round="round" :item-of="itemOf" :pending="round.outbox.length" :failed="round.failed.length"
      @retry-wrong="$emit('retry-wrong')" @next-batch="$emit('next-batch')" @back="$emit('back')" @retry-save="$emit('flush')" />

    <div v-else class="stage__body" :class="{ 'stage__body--rhythm': rhythmActive }" :inert="inputBlocked">
      <DictationPrevCard v-if="engine.previousCard && baseMode !== 'walkman'" :card="engine.previousCard" />
      <DictationWalkman v-if="baseMode === 'walkman'" :round="round" :item-of="itemOf" :player="player" :active="playbackActive" :blocked="tip" @commit="$emit('commit', $event)" />
      <template v-else>
        <div v-if="rhythmActive" class="stage__rhythm">
          <p>{{ t('vocabulary.dictation-points', { score }) }}</p>
          <div class="stage__track" aria-hidden="true">
            <span v-if="engine.phase === 'prompt'" :key="round.index" />
          </div>
        </div>
        <p class="stage__prompt">{{ t(engine.spec.promptKey) }}</p>
        <DictationTypeBody v-if="engine.spec.input === 'type'" ref="typeBody" :engine="engine" :large-font="settings.largeFont" />
        <DictationChoiceBody v-else :engine="engine" />
      </template>
    </div>

    <footer v-if="!engine.finished" class="stage__foot">
      <div class="stage__bar" role="progressbar" aria-valuemin="0" :aria-valuemax="stats.total" :aria-valuenow="stats.cleared" :aria-label="t('dictation.progress')">
        <span :style="{ width: percent + '%' }" />
      </div>
      <p class="stage__count">{{ stats.cleared }} / {{ stats.total }}<template v-if="round.streak > 1"> · {{ t('dictation.streak', { count: round.streak }) }}</template></p>
    </footer>

    <p class="sr-only" role="status" aria-live="polite">{{ engine.announce.key ? t(engine.announce.key) + (engine.announce.n % 2 ? '' : '\u200b') : '' }}</p>

    <div v-if="tip" class="stage__tip" role="dialog" aria-modal="true" :aria-label="t('dictation.loop-tip-title')">
      <p>{{ t('dictation.loop-tip') }}</p>
      <button ref="tipButton" class="btn btn-primary btn-sm" type="button" @click="$emit('dismiss-tip')">{{ t('dictation.got-it') }}</button>
    </div>
  </section>
</template>

<script setup>
import { computed, nextTick, onBeforeUnmount, onMounted, reactive, ref, toRef, watch } from 'vue'
import { t } from '../../../i18n/index.js'
import DictationChoiceBody from './DictationChoiceBody.vue'
import DictationModeMenu from './DictationModeMenu.vue'
import DictationPrevCard from './DictationPrevCard.vue'
import DictationSummary from './DictationSummary.vue'
import DictationTypeBody from './DictationTypeBody.vue'
import DictationWalkman from './DictationWalkman.vue'
import { progress } from './dictationQueue.js'
import { useDictationSettings } from './dictationSettings.js'
import { playDictationSound, unlockDictationAudio } from './dictationSounds.js'
import { createKeyRouter, ignoresKey, isPrintableKey } from './practiceKeys.js'
import { useDictationPractice } from './useDictationPractice.js'

const props = defineProps({
  round: { type: Object, required: true },
  itemOf: { type: Function, required: true },
  library: { type: Function, required: true },
  player: { type: Object, required: true },
  active: { type: Boolean, default: true },
  suspended: { type: Boolean, default: false },
  tip: { type: Boolean, default: false }
})
const emit = defineEmits([
  'back', 'commit', 'flush', 'loop-tip', 'open-settings', 'toggle-word-list', 'mark-known', 'toggle-favorite',
  'retry-wrong', 'next-batch', 'dismiss-tip'
])
const { settings, update } = useDictationSettings()
const typeBody = ref(null)
const tipButton = ref(null)
const rhythm = ref(false)
const score = ref(0)
const baseMode = computed(() => props.round.modeOverride || settings.value.mode)
const playbackActive = computed(() => props.active && !props.suspended && !props.tip)
const inputBlocked = computed(() => !playbackActive.value)

const engine = reactive(useDictationPractice({
  round: toRef(props, 'round'), settings, baseMode: () => baseMode.value, player: props.player, itemOf: props.itemOf, library: props.library,
  active: () => playbackActive.value,
  commit: next => emit('commit', next), flush: () => emit('flush'), onLoopTip: () => emit('loop-tip'),
  focusInput: () => nextTick(() => { if (!inputBlocked.value) typeBody.value?.focus() })
}))
const stats = computed(() => progress(props.round))
const rhythmActive = computed(() => rhythm.value && engine.mode === 'dictation')
const percent = computed(() => (stats.value.total ? Math.round((stats.value.cleared / stats.value.total) * 100) : 0))

function setMode(mode) {
  if (props.round.modeOverride) emit('commit', { ...props.round, modeOverride: null })
  void update({ mode })
}

const router = createKeyRouter({
  getShortcuts: () => settings.value.shortcuts,
  getGroup: () => 'dictation',
  inputIsEmpty: () => engine.typed === ''
})

const panelActions = {
  markKnown: () => emit('mark-known', engine.shown?.id),
  favorite: () => emit('toggle-favorite', engine.shown?.id),
  toggleWordList: () => emit('toggle-word-list')
}

function dispatch(action, event) {
  const isChoice = action.startsWith('choice')
  if (isChoice && engine.spec.input !== 'choice') return
  if (event.key === 'Tab' && !event.target?.matches?.('[data-dictation-input]')) return
  event.preventDefault()
  if (panelActions[action]) panelActions[action]()
  else engine.act(action)
}

function onKeyDown(event) {
  if (inputBlocked.value || baseMode.value === 'walkman' || engine.finished || ignoresKey(event)) return
  unlockDictationAudio()
  if (event.key === 'Enter' && engine.phase === 'prompt' && engine.spec.input === 'type' && !event.isComposing) {
    event.preventDefault()
    return engine.submitTyped()
  }
  const action = router.onKeyDown(event)
  if (action) return dispatch(action, event)
  if (engine.spec.input === 'type' && isPrintableKey(event)) playDictationSound('key', settings.value)
}

function onKeyUp(event) {
  if (inputBlocked.value || baseMode.value === 'walkman' || engine.finished) return
  const action = router.onKeyUp(event)
  if (action) dispatch(action, event)
}

watch(inputBlocked, (blocked) => {
  if (blocked) router.reset()
  else engine.refocus()
})

watch(() => props.tip, async (open) => {
  if (!open) return
  await nextTick()
  if (props.active) tipButton.value?.focus()
})

watch(() => engine.finished, (done) => {
  if (done && playbackActive.value) playDictationSound('complete', settings.value)
})

watch(() => props.round.history.length, (count, previous) => {
  if (!rhythmActive.value || count <= previous) return
  if (props.round.history[count - 1]?.correct) score.value += settings.value.showMeaning ? 100 : 120
})

onMounted(() => {
  window.addEventListener('keydown', onKeyDown)
  window.addEventListener('keyup', onKeyUp)
})
onBeforeUnmount(() => {
  window.removeEventListener('keydown', onKeyDown)
  window.removeEventListener('keyup', onKeyUp)
})
</script>

<style scoped>
.stage { container: dictation-stage / inline-size; position: relative; display: grid; gap: var(--anth-space-4); min-height: 26rem; }
.stage__head { display: flex; flex-wrap: wrap; align-items: center; gap: var(--anth-space-2); }
.stage__title { margin: 0; flex: 1; font-family: var(--anth-font-serif); }
.stage__body { position: relative; display: grid; gap: var(--anth-space-4); justify-items: center; align-content: center; padding: var(--anth-space-6) var(--anth-space-3); }
.stage__prompt { margin: 0; color: var(--anth-ink-muted); }
.stage__body--rhythm { overflow: hidden; }
.stage__rhythm { width: min(100%, 24rem); text-align: center; }
.stage__rhythm p { margin: 0 0 var(--anth-space-2); font-variant-numeric: tabular-nums; }
.stage__track {
  height: 3.5rem;
  border-block-end: 2px solid var(--anth-accent);
  background: repeating-linear-gradient(90deg, transparent 0 24%, var(--anth-rule) 24% 25%);
  position: relative;
  perspective: 12rem;
}
.stage__track span {
  position: absolute;
  inset: 1rem 37%;
  background: var(--anth-accent);
  border-radius: var(--anth-radius-card, .4rem);
  opacity: .8;
  animation: dictation-beat 4s ease-out both;
}
@keyframes dictation-beat {
  from { transform: translate3d(0, -55%, -7rem); opacity: .2; }
  to { transform: translate3d(0, 50%, 0); opacity: .8; }
}
@media (prefers-reduced-motion: reduce) {
  .stage__track span { animation: none; }
}
@container dictation-stage (min-width: 75rem) {
  .stage__body { grid-template-columns: 15rem minmax(0, 1fr) 15rem; column-gap: var(--anth-space-4); align-items: start; }
  .stage__body > :deep(.prev-card) { grid-column: 1; grid-row: 1 / span 8; }
  .stage__body > :not(.prev-card) { grid-column: 2; }
}
.stage__foot { display: grid; gap: var(--anth-space-2); }
.stage__bar { height: 6px; border-radius: 3px; background: var(--anth-rule); overflow: hidden; }
.stage__bar span { display: block; height: 100%; background: var(--anth-accent); transition: width 0.2s; }
.stage__count { margin: 0; color: var(--anth-ink-muted); font-size: var(--anth-text-small-size); }
.stage__tip { position: absolute; inset: auto 0 4rem; margin-inline: auto; width: min(100%, 26rem); display: grid; gap: var(--anth-space-3); justify-items: center; padding: var(--anth-space-4); border: 1px solid var(--anth-rule); border-radius: var(--anth-radius-card); background: var(--anth-surface-raised); box-shadow: var(--anth-shadow-lg); text-align: center; }
.stage__tip p { margin: 0; }
</style>
