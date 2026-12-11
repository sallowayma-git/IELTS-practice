<template>
  <div class="summary" data-dictation-summary>
    <h3>{{ t('dictation.round-complete') }}</h3>
    <p class="summary__accuracy">{{ t('dictation.accuracy', { percent }) }}</p>
    <p>{{ t('dictation.summary-counts', { correct: stats.correct, wrong: stats.wrong.length, total: stats.total }) }}</p>
    <ul v-if="rows.length" class="summary__wrong">
      <li v-for="row in rows" :key="row.itemId">
        <strong lang="en">{{ row.item.term }}</strong>
        <DictationLetterDiff v-if="row.diff" :diff="row.diff" />
        <span v-else-if="row.skipped" class="summary__skipped">{{ t('dictation.skipped') }}</span>
        <span class="summary__meaning">{{ row.item.definition }}</span>
      </li>
    </ul>
    <p v-if="pending" class="inline-message" role="status">
      {{ t('dictation.pending-saves', { count: pending }) }}
      <button class="btn btn-secondary btn-sm" type="button" @click="$emit('retry-save')">{{ t('dictation.retry-save') }}</button>
    </p>
    <p v-if="failed" class="inline-message inline-message-error" role="alert">{{ t('dictation.failed-saves', { count: failed }) }}</p>
    <div class="summary__actions">
      <button v-if="rows.length" class="btn btn-primary" type="button" @click="$emit('retry-wrong')">{{ t('dictation.retry-wrong', { count: rows.length }) }}</button>
      <button v-if="hasNext" class="btn btn-secondary" type="button" @click="$emit('next-batch')">{{ t('dictation.next-batch') }}</button>
      <button class="btn btn-ghost" type="button" @click="$emit('back')">{{ t('dictation.back') }}</button>
    </div>
  </div>
</template>

<script setup>
import { computed } from 'vue'
import { t } from '../../../i18n/index.js'
import DictationLetterDiff from './DictationLetterDiff.vue'
import { hasNextBatch, summarize } from './dictationQueue.js'
import { closestDiff } from './letterDiff.js'

const props = defineProps({
  round: { type: Object, required: true },
  itemOf: { type: Function, required: true },
  pending: { type: Number, default: 0 },
  failed: { type: Number, default: 0 }
})
defineEmits(['retry-wrong', 'next-batch', 'back', 'retry-save'])

const stats = computed(() => summarize(props.round))
const percent = computed(() => Math.round(stats.value.accuracy * 100))
const hasNext = computed(() => hasNextBatch(props.round))
const rows = computed(() => stats.value.wrong.map(entry => ({ ...entry, item: props.itemOf(entry.itemId) })).filter(row => row.item)
  .map(row => ({ ...row, diff: row.typed ? closestDiff(row.item.term, row.typed) : null })))
</script>

<style scoped>
.summary { display: grid; gap: var(--anth-space-3); justify-items: start; }
.summary :is(h3, p, ul) { margin: 0; }
.summary__accuracy { font-size: var(--anth-text-xl); font-family: var(--anth-font-serif); }
.summary__wrong { display: grid; gap: var(--anth-space-2); padding: 0; list-style: none; width: 100%; }
.summary__wrong li { display: flex; flex-wrap: wrap; gap: var(--anth-space-3); align-items: baseline; padding-block: var(--anth-space-2); border-bottom: 1px solid var(--anth-rule); }
.summary__meaning, .summary__skipped { color: var(--anth-ink-muted); }
.summary__actions { display: flex; flex-wrap: wrap; gap: var(--anth-space-2); }
</style>
