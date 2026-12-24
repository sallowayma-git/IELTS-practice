<template>
  <div class="history-toolbar" role="toolbar" :aria-label="t('history.history-toolbar')">
    <input
      id="history-search"
      v-model="search"
      type="text"
      class="input history-toolbar__search"
      :placeholder="t('history.search-by-question-or-essay-text')"
      :aria-label="t('history.search-by-question-or-essay-text')"
      autocomplete="off"
    />

    <div class="history-toolbar__actions">
      <span v-if="filtered" class="history-toolbar__active">
        {{ t('history.filtered') }}
        <button type="button" class="btn btn-ghost btn-sm" data-history-clear-filters @click="$emit('clear')">{{ t('reading.clear') }}</button>
      </span>
      <button
        type="button"
        class="btn btn-secondary btn-sm"
        aria-controls="history-filter-panel"
        :aria-expanded="filtersOpen ? 'true' : 'false'"
        data-history-toggle="filters"
        @click="filtersOpen = !filtersOpen"
      >
        {{ t('history.filters') }}
      </button>
      <slot />
    </div>
  </div>
</template>

<script setup>
import { t } from '../../../i18n/index.js'
const search = defineModel('search', { type: String, default: '' })
const filtersOpen = defineModel('filtersOpen', { type: Boolean, default: false })

defineProps({
  /** Any filter (panel or search) is narrowing the list. */
  filtered: { type: Boolean, default: false }
})
defineEmits(['clear'])
</script>

<style scoped>
.history-toolbar {
  display: flex;
  flex: 1 1 auto;
  flex-wrap: wrap;
  align-items: center;
  justify-content: space-between;
  gap: var(--anth-space-2) var(--anth-space-4);
  min-width: 0;
}

.history-toolbar__search {
  flex: 1 1 14rem;
  max-width: 22rem;
}

.history-toolbar__actions {
  display: flex;
  align-items: center;
  gap: var(--anth-space-2);
  margin-left: auto;
}

.history-toolbar__active {
  color: var(--anth-ink-muted);
  font-size: var(--anth-text-small-size);
  white-space: nowrap;
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
}

.history-toolbar__actions [aria-expanded='true'] {
  color: var(--anth-ink);
}

@media (max-width: 1100px), (max-height: 800px) {
  .history-toolbar { flex: 1 1 0; flex-wrap: nowrap; gap: var(--anth-space-2); }
  .history-toolbar__search { flex: 1 1 0; min-width: 0; }
  .history-toolbar__actions { flex: none; gap: var(--anth-space-1); }
  .history-toolbar__actions :deep(.btn-sm) { min-height: 36px; }
}

@media (max-width: 640px) {
  .history-toolbar { flex-basis: 100%; }
  /* The clear button says it; the label would push the row off a phone. */
  .history-toolbar__active { font-size: 0; }
}

@media (pointer: coarse) {
  .history-toolbar__actions :deep(.btn-sm) { min-height: 44px; }
}
</style>
