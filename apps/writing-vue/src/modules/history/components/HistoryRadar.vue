<template>
  <div class="history-radar">
    <svg viewBox="0 0 224 224" aria-hidden="true">
      <polygon v-for="band in [3, 6, 9]" :key="band" :points="polygon(rows.map(() => band))" class="history-radar__grid" />
      <line v-for="(_, index) in rows" :key="index" x1="112" y1="112"
        :x2="point(index, 9)[0]" :y2="point(index, 9)[1]" class="history-radar__grid" />
      <polygon :points="polygon(rows.map(row => row.average))" class="history-radar__average" />
      <polygon :points="polygon(rows.map(row => row.latest))" class="history-radar__latest" />
      <text v-for="(row, index) in rows" :key="row.key" :x="point(index, 10.5)[0]"
        :y="point(index, 10.5)[1]">{{ index + 1 }}</text>
    </svg>
    <table class="table history-radar__scores">
      <thead>
        <tr><th scope="col">{{ t('history.criterion') }}</th><th scope="col" class="num"><i class="latest"></i>{{ t('history.latest') }}</th>
          <th scope="col" class="num"><i class="average"></i>{{ t('history.average') }}</th></tr>
      </thead>
      <tbody>
        <tr v-for="(row, index) in rows" :key="row.key">
          <th scope="row">{{ index + 1 }}. {{ row.label }}</th>
          <td class="num">{{ row.latest.toFixed(1) }}</td>
          <td class="num">{{ row.average.toFixed(1) }}</td>
        </tr>
      </tbody>
    </table>
  </div>
</template>

<script setup>
import { t } from '../../../i18n/index.js'
defineProps({ rows: { type: Array, required: true } })

function point(index, band) {
  const angle = index * Math.PI / 2 - Math.PI / 2
  const radius = band / 9 * 82
  return [112 + radius * Math.cos(angle), 112 + radius * Math.sin(angle)]
}

function polygon(scores) {
  return scores.map((band, index) => point(index, Math.min(9, Math.max(0, band))).join(',')).join(' ')
}
</script>

<style scoped>
.history-radar {
  --radar-latest: var(--anth-accent);
  --radar-average: var(--anth-ink-muted);
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: var(--anth-space-3);
}
.history-radar svg { flex: 1 1 10rem; width: min(100%, 15rem); max-width: 15rem; margin-inline: auto; }
.history-radar__scores { flex: 1 1 13rem; width: auto; }
.history-radar__grid { stroke: var(--anth-rule); fill: none; }
.history-radar__average { fill: none; stroke: var(--radar-average); stroke-dasharray: 4 3; stroke-width: 2; }
.history-radar__latest { fill: var(--radar-latest); fill-opacity: .12; stroke: var(--radar-latest); stroke-width: 2; }
.history-radar text { fill: var(--anth-ink-muted); text-anchor: middle; dominant-baseline: middle; font-size: 12px; }
.history-radar i { display: inline-block; width: .7rem; margin-right: .25rem; vertical-align: middle; }
.history-radar i.latest { border-top: 2px solid var(--radar-latest); }
.history-radar i.average { border-top: 2px dashed var(--radar-average); }
</style>
