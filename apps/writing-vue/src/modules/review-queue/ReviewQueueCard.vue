<script setup>
import { computed, ref } from 'vue'
import { formatUiDate, t } from '@/i18n/index.js'
import MemoryCurve from '../memory/MemoryCurve.vue'
import MemoryBin from '../memory/MemoryBin.vue'
import { dueText } from '../memory/memoryBins.js'

const props = defineProps({
  entry: { type: Object, required: true },
  primary: { type: Boolean, default: false },
  now: { type: Number, default: undefined }
})
defineEmits(['review', 'redo'])

const curveOpen = ref(false)
const curveId = computed(() => `review-curve-${props.entry.assetId}`)
const meta = computed(() => {
  const { activity, category, last } = props.entry
  return [
    t(activity === 'listening' ? 'memory.activity-listening' : 'memory.activity-reading'),
    category,
    t('memory.last-score', { correct: last.correctCount, total: last.questionCount }),
    formatUiDate(last.submittedAt, { month: 'numeric', day: 'numeric' })
  ].filter(Boolean).join(' · ')
})
</script>

<template>
  <article class="review-card" :data-review-asset="entry.assetId">
    <div class="review-card__main">
      <h3 class="review-card__title">{{ entry.title }}</h3>
      <p class="review-card__meta">{{ meta }}</p>
      <p class="review-card__tags">
        <MemoryBin :review="entry.review" />
        <span class="review-card__due">{{ dueText(entry.review, now) }}</span>
      </p>
    </div>
    <div class="review-card__actions">
      <button type="button" class="btn btn-sm" :class="primary ? 'btn-primary' : 'btn-secondary'" @click="$emit('review')">{{ t('memory.card-review') }}</button>
      <button type="button" class="btn btn-secondary btn-sm" @click="$emit('redo')">{{ t('memory.card-redo') }}</button>
      <button
        type="button"
        class="btn btn-ghost btn-sm"
        :aria-expanded="curveOpen ? 'true' : 'false'"
        :aria-controls="curveId"
        @click="curveOpen = !curveOpen"
      >{{ curveOpen ? t('memory.card-curve-hide') : t('memory.card-curve') }}</button>
    </div>
    <div v-if="curveOpen" :id="curveId" class="review-card__curve">
      <MemoryCurve :review="entry.review" :now="now" />
    </div>
  </article>
</template>

<style scoped>
.review-card {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: space-between;
  gap: var(--anth-space-3);
  min-width: 0;
  padding: var(--anth-space-4);
  border: 1px solid var(--anth-card-border);
  border-radius: var(--anth-radius-card, 12px);
  background: var(--anth-surface-raised);
  box-shadow: var(--anth-shadow-1);
}

.review-card__main { flex: 1 1 260px; min-width: 0; display: grid; gap: var(--anth-space-1); }
.review-card__title {
  margin: 0;
  font-family: var(--anth-font-serif);
  font-size: var(--anth-text-h3-size, 16px);
  line-height: var(--anth-text-h3-line, 24px);
  overflow-wrap: anywhere;
}
.review-card__meta { margin: 0; color: var(--anth-ink-muted); font-size: var(--anth-text-small-size, 13px); }
.review-card__tags { margin: 0; display: flex; flex-wrap: wrap; align-items: center; gap: var(--anth-space-2); }

.review-card__due { color: var(--anth-ink-soft); font-size: var(--anth-text-small-size, 13px); }

.review-card__actions { display: flex; flex-wrap: wrap; gap: var(--anth-space-2); }
.review-card__actions .btn { min-height: 40px; }
.review-card__curve { flex-basis: 100%; padding-top: var(--anth-space-2); border-top: 1px solid var(--anth-divider); }
</style>
