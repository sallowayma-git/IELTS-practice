<template>
  <article class="mcard" :class="{ 'mcard--current': current, 'mcard--selected': selected }" :tabindex="current || tabbable ? 0 : -1"
    :data-item-id="row.itemId" @click="$emit('focus-row', row)">
    <input class="mcard__check" type="checkbox" tabindex="-1" :checked="selected" :aria-label="t('dictation-mistakes.select-word', { term: row.term })"
      @click.stop @change="$emit('toggle', row)">
    <span class="mcard__badge" :title="t('dictation-mistakes.wrong-times', { n: row.wrongCount })">×{{ row.wrongCount }}</span>
    <p v-if="view.showWord" class="mcard__term" lang="en">{{ row.term }}</p>
    <p v-if="view.showWord && row.item.phonetic" class="mcard__phonetic">{{ row.item.phonetic }}</p>
    <p v-if="view.showWrong" class="mcard__wrong">
      <DictationLetterDiff v-if="row.lastWrongAnswer" :diff="diff" />
      <span v-else class="mcard__skipped">{{ t('dictation-mistakes.skipped') }}</span>
    </p>
    <p v-if="view.showMeaning" class="mcard__meaning">{{ meaning }}</p>
  </article>
</template>

<script setup>
import { computed } from 'vue'
import { t } from '../../../i18n/index.js'
import DictationLetterDiff from '../dictation/DictationLetterDiff.vue'
import { letterDiff } from '../dictation/letterDiff.js'
import { shortMeaning } from './mistakeView.js'

const props = defineProps({
  row: { type: Object, required: true },
  view: { type: Object, required: true },
  selected: { type: Boolean, default: false },
  current: { type: Boolean, default: false },
  tabbable: { type: Boolean, default: false }
})
defineEmits(['toggle', 'focus-row'])

const diff = computed(() => letterDiff(props.row.term, props.row.lastWrongAnswer))
const meaning = computed(() => shortMeaning(props.row.item.definition))
</script>

<style scoped>
.mcard { position: relative; display: grid; gap: var(--anth-space-1); align-content: start; min-height: 6rem; padding: var(--anth-space-3) var(--anth-space-3) var(--anth-space-3) calc(var(--anth-space-3) + 1.6rem); border: 1px solid var(--anth-rule); border-radius: var(--anth-radius-card); background: var(--anth-surface-raised); cursor: pointer; content-visibility: auto; contain-intrinsic-size: auto 6rem; }
.mcard p { margin: 0; }
.mcard--selected { background: var(--anth-accent-soft); }
.mcard--current { border-color: var(--anth-accent); box-shadow: 0 0 0 2px var(--anth-accent-soft); outline: none; }
.mcard__check { position: absolute; top: var(--anth-space-3); left: var(--anth-space-3); }
.mcard__badge { position: absolute; top: var(--anth-space-2); right: var(--anth-space-2); padding: 0 var(--anth-space-2); border-radius: var(--anth-radius-pill); background: var(--anth-danger-soft); color: var(--anth-danger); font-size: 0.8em; }
.mcard__term { font-family: var(--anth-font-serif); font-size: var(--anth-text-lg); font-weight: var(--anth-weight-semibold); padding-right: 2.5rem; overflow-wrap: anywhere; }
.mcard__phonetic, .mcard__skipped { color: var(--anth-ink-muted); font-size: 0.9em; }
.mcard__meaning { color: var(--anth-ink); font-size: 0.92em; }
</style>
