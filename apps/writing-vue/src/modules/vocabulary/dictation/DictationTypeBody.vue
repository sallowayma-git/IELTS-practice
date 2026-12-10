<template>
  <form class="type-body" data-dictation-prompt @submit.prevent>
    <DictationClue
      v-if="engine.shown" :item="engine.shown" :show-meaning="engine.showMeaning" :show-example="engine.showExample"
      :show-phonetic="engine.showPhonetic" :reveal="revealed" />
    <div class="type-body__actions">
      <button class="btn btn-ghost btn-sm" type="button" :aria-label="t('dictation.play-audio')" @click="engine.replay()">
        {{ t('dictation.play-audio') }}
      </button>
      <button v-if="!retyping" class="btn btn-ghost btn-sm" type="button" :aria-label="t('dictation.skip-word')" @click="engine.skip()">
        {{ t('dictation.skip-word') }}
      </button>
    </div>
    <label class="sr-only" :for="inputId">{{ t('dictation.input-label') }}</label>
    <input
      :id="inputId" ref="input" data-dictation-input v-model="engine.typed" class="type-body__input" :class="{ 'type-body__input--large': largeFont }"
      type="text" lang="en" maxlength="120" autocomplete="off" autocapitalize="off" autocorrect="off" spellcheck="false"
      @compositionstart="engine.composing = true" @compositionend="engine.composing = false" @keydown.enter.prevent>
    <div v-if="retyping" class="type-body__answer" role="status">
      <template v-if="engine.answerVisible">
        <span class="type-body__term" lang="en">{{ engine.shown.term }}</span>
        <DictationLetterDiff v-if="engine.hold.typed" :diff="heldDiff" />
      </template>
      <span v-else>{{ t('dictation.retype-hint') }}</span>
    </div>
    <p v-if="engine.countdown !== null && engine.countdown <= 2" class="type-body__countdown" role="timer">{{ engine.countdown }}</p>
    <p v-if="engine.notice" class="field-help" role="status">{{ t(engine.notice) }}</p>
  </form>
</template>

<script setup>
import { computed, ref } from 'vue'
import { t } from '../../../i18n/index.js'
import DictationClue from './DictationClue.vue'
import DictationLetterDiff from './DictationLetterDiff.vue'
import { closestDiff } from './letterDiff.js'

const props = defineProps({ engine: { type: Object, required: true }, largeFont: { type: Boolean, default: false } })
const input = ref(null)
const inputId = 'dictation-answer-input'
const retyping = computed(() => props.engine.phase === 'retype')
const revealed = computed(() => retyping.value && props.engine.answerVisible)
const heldDiff = computed(() => closestDiff(props.engine.shown.term, props.engine.hold.typed))

defineExpose({ focus: () => input.value?.focus() })
</script>

<style scoped>
.type-body { display: grid; gap: var(--anth-space-4); justify-items: center; width: 100%; }
.type-body__actions { display: flex; gap: var(--anth-space-2); }
.type-body__input { width: min(100%, 28rem); border: 0; border-bottom: 2px solid var(--anth-ink); background: transparent; color: var(--anth-ink); font: inherit; font-family: var(--anth-font-serif); font-size: var(--anth-text-lg); text-align: center; padding: var(--anth-space-2); }
.type-body__input--large { font-size: var(--anth-text-xl); }
.type-body__input:focus-visible { outline: 2px solid var(--anth-accent); outline-offset: 2px; }
.type-body__answer { display: flex; gap: var(--anth-space-3); align-items: baseline; color: var(--anth-danger); min-height: 1.5em; }
.type-body__term { color: var(--anth-success); font-family: var(--anth-font-serif); font-size: var(--anth-text-lg); }
.type-body__countdown { margin: 0; font-size: var(--anth-text-xl); color: var(--anth-accent); }
</style>
