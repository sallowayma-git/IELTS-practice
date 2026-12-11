<script setup>
import { computed, ref } from 'vue'
import { t } from '@/i18n/index.js'
import { niceScale } from './statsView.js'

// Generic stacked bar chart drawn as inline SVG. `bars` items carry
// { date, label, total, future, values: { [stackKey]: number } }.
const props = defineProps({
  title: { type: String, required: true },
  bars: { type: Array, required: true },
  stacks: { type: Array, required: true }, // [{ key, label, color }]
  tooltip: { type: Function, required: true }
})

const W = 640
const H = 220
const PAD = { left: 34, right: 8, top: 10, bottom: 26 }
const hovered = ref(-1)

const scale = computed(() => niceScale(Math.max(0, ...props.bars.map(b => b.total))))
const plotH = H - PAD.top - PAD.bottom
const band = computed(() => (W - PAD.left - PAD.right) / Math.max(1, props.bars.length))
const barW = computed(() => Math.min(36, band.value * 0.62))
const yOf = value => PAD.top + plotH - (value / scale.value.max) * plotH
const xOf = index => PAD.left + band.value * index + (band.value - barW.value) / 2
const labelEvery = computed(() => Math.ceil(props.bars.length / 10))

const columns = computed(() => props.bars.map((bar, index) => {
  let acc = 0
  const segments = props.stacks.flatMap(stack => {
    const value = bar.values[stack.key] || 0
    if (!value) return []
    const y = yOf(acc + value)
    const height = yOf(acc) - y
    acc += value
    return [{ key: stack.key, color: stack.color, y, height }]
  })
  return { bar, index, x: xOf(index), segments }
}))

const summary = computed(() => {
  const first = props.bars[0]?.date || ''
  const last = props.bars[props.bars.length - 1]?.date || ''
  return t('dictation-stats.chart-summary', { title: props.title, from: first, to: last })
})
// Touch pointers fire pointerenter on tap and never leave; only hover for mouse/pen.
function onEnter(event, index) {
  if (event.pointerType !== 'touch') hovered.value = index
}
function onLeave(event) {
  if (event.pointerType !== 'touch') hovered.value = -1
}
const tipText = computed(() => hovered.value < 0 ? '' : props.tooltip(props.bars[hovered.value]))
const tipLeft = computed(() => `${((PAD.left + band.value * (hovered.value + 0.5)) / W) * 100}%`)
</script>

<template>
  <figure class="stats-chart">
    <svg :viewBox="`0 0 ${W} ${H}`" role="img" :aria-label="summary" preserveAspectRatio="xMidYMid meet">
      <title>{{ summary }}</title>
      <g class="stats-chart__grid">
        <g v-for="tick in scale.ticks" :key="tick">
          <line :x1="PAD.left" :x2="W - PAD.right" :y1="yOf(tick)" :y2="yOf(tick)" />
          <text :x="PAD.left - 6" :y="yOf(tick) + 4" text-anchor="end">{{ tick }}</text>
        </g>
      </g>
      <g v-for="col in columns" :key="col.bar.date" tabindex="0" class="stats-chart__col"
        :class="{ 'is-future': col.bar.future, 'is-hover': hovered === col.index }" :aria-label="tooltip(col.bar)"
        @pointerenter="onEnter($event, col.index)" @pointerleave="onLeave" @focus="hovered = col.index"
        @blur="hovered = -1" @keydown.esc="hovered = -1">
        <rect class="stats-chart__hit" :x="PAD.left + band * col.index" :y="PAD.top" :width="band" :height="plotH" />
        <rect v-for="seg in col.segments" :key="seg.key" class="stats-chart__bar" :x="col.x" :y="seg.y"
          :width="barW" :height="seg.height" :fill="seg.color" rx="2" />
        <text v-if="col.index % labelEvery === 0" class="stats-chart__x" :x="col.x + barW / 2" :y="H - 8" text-anchor="middle">{{ col.bar.label }}</text>
      </g>
    </svg>
    <div v-if="tipText" class="stats-chart__tip" :style="{ left: tipLeft }">{{ tipText }}</div>
    <ul class="stats-chart__legend">
      <li v-for="stack in stacks" :key="stack.key"><i :style="{ background: stack.color }" />{{ stack.label }}</li>
    </ul>
    <table class="stats-chart__sr">
      <caption>{{ summary }}</caption>
      <thead>
        <tr><th>{{ t('dictation-stats.table-day') }}</th><th v-for="s in stacks" :key="s.key">{{ s.label }}</th></tr>
      </thead>
      <tbody>
        <tr v-for="bar in bars" :key="bar.date">
          <th>{{ bar.label }}</th><td v-for="s in stacks" :key="s.key">{{ bar.values[s.key] || 0 }}</td>
        </tr>
      </tbody>
    </table>
  </figure>
</template>

<style scoped>
.stats-chart { position: relative; margin: 0; }
.stats-chart svg { display: block; width: 100%; height: auto; }
.stats-chart__grid line { stroke: var(--anth-rule); stroke-dasharray: 2 3; }
.stats-chart__grid text, .stats-chart__x { fill: var(--anth-ink-muted); font-size: 11px; }
.stats-chart__sr {
  position: absolute; width: 1px; height: 1px; padding: 0; margin: -1px; overflow: hidden;
  clip: rect(0 0 0 0); white-space: nowrap; border: 0;
}
.stats-chart__col { outline: none; }
.stats-chart__col:focus-visible .stats-chart__hit { fill: var(--anth-accent-soft); stroke: var(--anth-accent); stroke-width: 1.5; }
.stats-chart__hit { fill: transparent; }
.is-hover .stats-chart__sr {
  position: absolute; width: 1px; height: 1px; padding: 0; margin: -1px; overflow: hidden;
  clip: rect(0 0 0 0); white-space: nowrap; border: 0;
}
.stats-chart__col { outline: none; }
.stats-chart__col:focus-visible .stats-chart__hit { fill: var(--anth-accent-soft); stroke: var(--anth-accent); stroke-width: 1.5; }
.stats-chart__hit { fill: var(--anth-accent-soft); opacity: 0.5; }
.is-future .stats-chart__bar { opacity: 0.85; }
.stats-chart__tip {
  position: absolute; top: 0; transform: translate(-50%, -100%); white-space: nowrap; pointer-events: none;
  padding: var(--anth-space-1) var(--anth-space-2); border: 1px solid var(--anth-rule-strong);
  border-radius: var(--anth-radius-chip); background: var(--anth-surface-raised); color: var(--anth-ink); font-size: 12px;
}
.stats-chart__legend { display: flex; flex-wrap: wrap; gap: var(--anth-space-3); margin: var(--anth-space-2) 0 0; padding: 0; list-style: none; color: var(--anth-ink-muted); font-size: 12px; }
.stats-chart__legend li { display: inline-flex; align-items: center; gap: var(--anth-space-1); }
.stats-chart__legend i { width: 10px; height: 10px; border-radius: 2px; }
</style>
