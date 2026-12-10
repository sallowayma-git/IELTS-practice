<template>
  <div class="mtool" role="search">
    <MistakeMultiSelect v-for="spec in specs" :key="spec.key" :label="spec.label" :options="spec.options"
      :model-value="filters[spec.key]" @update:model-value="set(spec.key, $event)" />
    <label class="sr-only" for="mistake-search">{{ t('dictation-mistakes.search') }}</label>
    <input id="mistake-search" class="input mtool__search" type="search" :placeholder="t('dictation-mistakes.search')"
      :value="filters.query" @input="set('query', $event.target.value)">
    <button v-if="filtersActive" type="button" class="btn btn-ghost" @click="$emit('clear-filters')">{{ t('dictation-mistakes.clear-filters') }}</button>
    <label class="mtool__all">
      <input type="checkbox" :checked="allChosen" :disabled="!total" @change="$emit('toggle-all')">
      <span>{{ t('dictation-mistakes.select-all') }}</span>
    </label>
    <MistakeViewMenu :view="view" @toggle="$emit('toggle-view', $event)" />
  </div>
</template>

<script setup>
import { computed } from 'vue'
import { t } from '../../../i18n/index.js'
import MistakeMultiSelect from './MistakeMultiSelect.vue'
import MistakeViewMenu from './MistakeViewMenu.vue'
import { LATEST_SESSION } from './mistakeFacets.js'

const props = defineProps({
  filters: { type: Object, required: true },
  facets: { type: Object, required: true },
  view: { type: Object, required: true },
  allChosen: { type: Boolean, default: false },
  total: { type: Number, default: 0 },
  filtersActive: { type: Boolean, default: false },
  listTitle: { type: Function, required: true },
  dayLabel: { type: Function, required: true }
})
const emit = defineEmits(['update:filters', 'toggle-all', 'toggle-view', 'clear-filters'])

function set(key, value) { emit('update:filters', { ...props.filters, [key]: value }) }

const label = (options, text) => options.map(o => ({ ...o, label: text(o.value) }))
const dateText = value => (value === LATEST_SESSION ? t('dictation-mistakes.latest-session') : props.dayLabel(value))
const specs = computed(() => [
  { key: 'dates', label: t('dictation-mistakes.filter-date'), options: label(props.facets.dates, dateText) },
  { key: 'lists', label: t('dictation-mistakes.filter-list'), options: label(props.facets.lists, props.listTitle) },
  { key: 'counts', label: t('dictation-mistakes.filter-count'), options: label(props.facets.counts, n => t('dictation-mistakes.wrong-times', { n })) },
  { key: 'modes', label: t('dictation-mistakes.filter-mode'), options: label(props.facets.modes, m => t(`dictation-mistakes.mode-${m}`)) }
])
</script>

<style scoped>
.mtool { display: flex; flex-wrap: wrap; align-items: center; gap: var(--anth-space-2); }
.mtool__search { flex: 1 1 10rem; min-width: 8rem; max-width: 18rem; }
.mtool__all { display: inline-flex; align-items: center; gap: var(--anth-space-2); margin-inline-start: auto; cursor: pointer; }
</style>
