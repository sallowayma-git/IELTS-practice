<template>
  <div class="choice-body" data-dictation-prompt>
    <DictationClue
      v-if="engine.shown" :item="engine.shown" :show-word="engine.spec.showWord" :show-phonetic="engine.showPhonetic"
      :show-example="engine.showExample" :reveal="engine.spec.showWord || Boolean(engine.hold)" />
    <button class="btn btn-ghost btn-sm" type="button" :aria-label="t('dictation.play-audio')" @click="engine.replay()">{{ t('dictation.play-audio') }}</button>
    <ol class="choice-body__options">
      <li v-for="(option, index) in engine.choices" :key="option.itemId">
        <button class="choice-body__option" type="button" :class="optionClass(index, option)" :disabled="locked" @click="engine.pick(index)">
          <kbd>{{ keyLabel(index) }}</kbd> {{ option.text }}
        </button>
      </li>
      <li>
        <button class="choice-body__option" type="button" :disabled="locked" @click="engine.pick(-1)"><kbd>{{ keyLabel(4) }}</kbd> {{ t('dictation.dont-know') }}</button>
      </li>
    </ol>
    <p v-if="engine.notice" class="field-help" role="status">{{ t(engine.notice) }}</p>
    <p v-if="engine.countdown !== null && engine.countdown <= 2" class="choice-body__countdown" role="timer">{{ engine.countdown }}</p>
  </div>
</template>

<script setup>
import { computed } from 'vue'
import { t } from '../../../i18n/index.js'
import DictationClue from './DictationClue.vue'
import { useDictationSettings } from './dictationSettings.js'
import { shortcutBindings } from './dictationShortcuts.js'

const props = defineProps({ engine: { type: Object, required: true } })
const { settings } = useDictationSettings()
const combos = computed(() => {
  const bound = new Map()
  for (const [combo, action] of shortcutBindings(settings.value.shortcuts).dictation) bound.set(action, combo)
  return bound
})
const keyLabel = index => combos.value.get(`choice${index + 1}`) || String(index + 1)
const locked = computed(() => props.engine.phase !== 'prompt')

function optionClass(index, option) {
  const picked = props.engine.picked
  if (!picked) return ''
  if (picked.revealCorrect && option.correct) return 'is-correct'
  return picked.index === index && picked.correct === false ? 'is-wrong' : ''
}
</script>

<style scoped>
.choice-body { display: grid; gap: var(--anth-space-4); justify-items: center; width: 100%; }
.choice-body__options { display: grid; gap: var(--anth-space-2); width: min(100%, 36rem); margin: 0; padding: 0; list-style: none; }
.choice-body__option { width: 100%; text-align: left; padding: var(--anth-space-3); border: 1px solid var(--anth-rule); border-radius: var(--anth-radius-card); background: var(--anth-surface); color: var(--anth-ink); font: inherit; cursor: pointer; }
.choice-body__option:disabled { cursor: default; }
.choice-body__option kbd { color: var(--anth-ink-muted); margin-right: var(--anth-space-2); }
.choice-body__option.is-correct { border-color: var(--anth-success); background: var(--anth-success-soft); }
.choice-body__option.is-wrong { border-color: var(--anth-danger); background: var(--anth-danger-soft); }
.choice-body__countdown { margin: 0; font-size: var(--anth-text-xl); color: var(--anth-accent); }
</style>
