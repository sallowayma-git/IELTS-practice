<template>
  <div class="history-selection" role="region" :aria-label="t('history.select-records')">
    <span class="history-selection__count t-num" aria-live="polite">{{ t('history.selected') }} {{ count }} {{ t('reading.records-2') }}</span>
    <button type="button" class="btn btn-danger-ghost btn-sm" :disabled="count === 0" data-history-delete @click="$emit('delete')">{{ t('reading.delete') }}</button>
    <button type="button" class="btn btn-ghost btn-sm" :disabled="!hasRows" data-history-select-page @click="$emit('select-page')">{{ t('history.select-this-page') }}</button>
    <button type="button" class="btn btn-ghost btn-sm" data-history-cancel @click="$emit('cancel')">{{ t('reading.cancel') }}</button>
    <button
      type="button"
      class="btn btn-danger-ghost btn-sm history-selection__clear"
      :disabled="!canClear"
      data-history-clear-all
      @click="$emit('clear-all')"
    >
      {{ clearLabel }}
    </button>
  </div>
</template>

<script setup>
import { t } from '../../../i18n/index.js'
defineProps({
  count: { type: Number, default: 0 },
  hasRows: { type: Boolean, default: false },
  canClear: { type: Boolean, default: false },
  clearLabel: { type: String, required: true }
})
defineEmits(['delete', 'select-page', 'cancel', 'clear-all'])
</script>

<style scoped>
.history-selection {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: var(--anth-space-2) var(--anth-space-3);
  padding-top: var(--anth-space-2);
  border-top: 1px solid var(--anth-rule);
}

.history-selection__count {
  margin-right: var(--anth-space-2);
  color: var(--anth-ink-soft);
  font-size: var(--anth-text-small-size);
}

.history-selection__clear {
  margin-left: auto;
}
</style>
