<template>
  <aside class="prev-card" data-dictation-feedback :aria-label="t('dictation.previous-word')">
    <p class="prev-card__label">{{ t('dictation.previous-word') }}</p>
    <p class="prev-card__term" lang="en">
      <DictationLetterDiff v-if="card.diff && card.typed" :diff="card.diff" />
      <template v-else>{{ card.item.term }}</template>
    </p>
    <p v-if="card.diff && card.typed" class="prev-card__answer" lang="en">{{ card.item.term }}</p>
    <p v-if="card.item.phonetic" class="prev-card__meta" lang="en">{{ card.item.phonetic }}</p>
    <p v-if="card.item.definition" class="prev-card__meta">{{ card.item.definition }}</p>
  </aside>
</template>

<script setup>
import { t } from '../../../i18n/index.js'
import DictationLetterDiff from './DictationLetterDiff.vue'

defineProps({ card: { type: Object, required: true } })
</script>

<style scoped>
/* Compact single row by default; DictationStage promotes it to a side column when wide. */
.prev-card { box-sizing: border-box; width: 100%; max-width: 40rem; display: flex; flex-wrap: wrap; align-items: baseline; gap: var(--anth-space-1) var(--anth-space-3); padding: var(--anth-space-2) var(--anth-space-3); border: 1px solid var(--anth-rule); border-radius: var(--anth-radius-card); background: var(--anth-surface-raised); font-size: var(--anth-text-small-size); }
.prev-card p { margin: 0; }
.prev-card__label { color: var(--anth-ink-muted); }
.prev-card__term { font-size: var(--anth-text-body-lg-size); }
.prev-card__answer { color: var(--anth-success); }
.prev-card__meta { color: var(--anth-ink-muted); }
@container dictation-stage (min-width: 75rem) {
  .prev-card { display: block; max-width: 15rem; }
}
</style>
