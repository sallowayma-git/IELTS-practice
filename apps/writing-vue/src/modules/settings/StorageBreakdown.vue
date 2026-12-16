<template>
  <div class="storage-summary">
    <div class="storage-chart" :style="{ background: chart.fill }">
      <div>
        <span>{{ t('storage.total') }}</span>
        <strong>{{ formatBytes(chart.total) }}</strong>
      </div>
    </div>
    <ul class="storage-legend">
      <li v-for="item in chart.rows" :key="item.key" :data-storage-key="item.key">
        <i :style="{ background: item.color }" aria-hidden="true" />
        <div>
          <strong>{{ t('storage.' + item.key) }}</strong>
          <span>{{ formatBytes(item.bytes) }} · {{ item.percent }}</span>
        </div>
        <slot :item="item" />
      </li>
    </ul>
  </div>
</template>

<script setup>
import { t } from '@/i18n/index.js'
import { formatBytes } from './storageUsage.js'
defineProps({ chart: { type: Object, required: true } })
</script>

<style scoped>
.storage-summary {
  display: flex;
  flex-wrap: wrap;
  gap: var(--anth-space-4) var(--anth-space-7);
  align-items: center;
  justify-content: center;
}
.storage-chart {
  display: grid;
  place-items: center;
  width: clamp(148px, 22vw, 190px);
  aspect-ratio: 1;
  border-radius: 50%;
}
.storage-chart > div {
  display: grid;
  place-content: center;
  text-align: center;
  width: 74%;
  aspect-ratio: 1;
  background: var(--anth-surface-raised);
  border-radius: inherit;
}
.storage-chart strong { font-size: clamp(15px, 2.2vw, 20px); }
.storage-legend { flex: 1 1 18rem; min-width: 0; margin: 0; padding: 0; list-style: none; }
.storage-legend li {
  display: grid;
  grid-template-columns: auto minmax(0, 1fr) auto;
  align-items: center;
  gap: var(--anth-space-2);
  padding-block: var(--anth-space-2);
}
.storage-legend i { width: 10px; height: 10px; border-radius: 50%; }
.storage-legend strong { font-weight: var(--anth-weight-medium); }
.storage-summary span { display: block; color: var(--anth-ink-muted); font-size: var(--anth-text-small-size); }
.storage-summary { font-variant-numeric: tabular-nums; }
.storage-legend li + li { border-top: 1px solid var(--anth-rule); }
</style>
