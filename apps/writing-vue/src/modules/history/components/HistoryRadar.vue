<template>
  <div class="history-radar" :class="{ 'is-dense': dense }">
    <div class="legend">
      <button v-for="key in keys" :key="key" type="button" :aria-pressed="shown[key]"
        :disabled="shown[key] && !shown[key === 'latest' ? 'average' : 'latest']" @click="shown[key] = !shown[key]">
        <i :class="key"></i>{{ t('history.' + key) }}
      </button>
    </div>
    <div class="plot" @pointerleave="leave" @keydown.esc="active = -1">
      <svg :viewBox="dense ? '-230 -172 460 344' : '-180 -158 360 316'" aria-hidden="true">
        <polygon v-for="fraction in [0.25, 0.5, 0.75, 1]" :key="fraction" :points="ring(fraction)" class="grid" />
        <line v-for="(row, i) in rows" :key="row.key" :x2="xy(i)[0]" :y2="xy(i)[1]" class="grid"/>
        <g v-for="key in keys" :key="key">
          <template v-if="shown[key]">
            <path :d="trace(key)" :class="key" :fill-opacity="key === 'latest' && complete ? .13 : 0" />
            <template v-for="(row, i) in rows" :key="row.key">
              <circle v-if="row[key] != null" :cx="xy(i, row[key]/max)[0]" :cy="xy(i, row[key]/max)[1]"
                :r="active === i ? 4 : 2.8" :class="key" />
            </template>
          </template>
        </g>
        <path v-for="(row, i) in rows" :key="row.key" :d="sector(i)" fill="transparent"
          @pointerenter="active = i" @click="active = i" />
      </svg>
      <button v-for="(row, i) in rows" :key="row.key" type="button" class="axis"
        :style="position(i)" :aria-label="description(row)" :class="{ selected: i === active, missing: row.latest == null }"
        @pointerenter="active = i" @focus="active = i" @blur="active = -1" @click="active = i">{{ row.label }}</button>
      <div v-if="rows[active]" class="tip" role="status">
        <strong>{{ rows[active].label }}</strong>
        <template v-if="rows[active].latest != null">
          <span v-for="key in keys" :key="key">{{ t('history.' + key) }} {{ value(rows[active][key]) }}</span>
          <span>{{ t('history.difference') }} {{ difference(rows[active]) }}</span>
        </template>
        <span v-else>{{ t('history.no-sample') }}</span>
      </div>
    </div>
  </div>
</template>

<script setup>
import { reactive, ref, watch, computed } from 'vue'
import { t } from '@/i18n/index.js'
const props = defineProps({ rows: { type: Array, required: true }, max: { type: Number, default: 9 }, unit: { type: String, default: '' } })
const active = ref(-1)
const keys = ['average', 'latest']
const shown = reactive({ average: true, latest: true })
const dense = computed(() => props.rows.length > 8)
const complete = computed(() => props.rows.every(row => row.latest != null))
watch(() => props.rows, () => { active.value = -1 })
function leave(event) {
  if (event.pointerType === 'mouse') active.value = -1
}
function value(number) { return number.toFixed(1) + props.unit }
function difference(row) {
  const diff = row.latest - row.average
  return (diff > 0 ? '+' : '') + diff.toFixed(1) + (props.unit === '%' ? ' pp' : '')
}
function description(row) {
  if (row.latest == null) return row.label + ' · ' + t('history.no-sample')
  return [row.label, ...keys.map(key => t('history.' + key) + ' ' + value(row[key])), difference(row)].join(' · ')
}
function xy(index, fraction = 1) {
  const angle = index * 2 * Math.PI / props.rows.length
  const rx = dense.value ? 96 : 99
  const ry = dense.value ? 96 : 108
  return [Math.sin(angle) * rx * fraction, -Math.cos(angle) * ry * fraction]
}
function position(i) {
  if (!dense.value) {
    const [x, y] = xy(i)
    return { left: (50 + x * .39) + '%', top: (50 + y * .39) + '%' }
  }
  const angle = i * 2 * Math.PI / props.rows.length
  const sin = Math.sin(angle)
  const cos = -Math.cos(angle)
  const x = sin * 110
  const y = cos * 140
  const left = ((230 + x) / 460) * 100 + '%'
  const top = ((172 + y) / 344) * 100 + '%'
  if (Math.abs(sin) < 0.18) {
    return { left, top, transform: 'translate(-50%, -50%)', textAlign: 'center' }
  }
  if (sin > 0) {
    return { left, top, transform: 'translate(0, -50%)', textAlign: 'left' }
  }
  return { left, top, transform: 'translate(-100%, -50%)', textAlign: 'right' }
}
function ring(fraction) { return props.rows.map((_, i) => xy(i, fraction).join(',')).join(' ') }
function sector(i) {
  return 'M0 0 L' + xy(i - .5, 1.6) + ' L' + xy(i, 1.6) + ' L' + xy(i + .5, 1.6) + 'Z'
}
function trace(key) {
  const rows = props.rows
  return rows.concat(rows[0]).map((row, i) => {
    if (row[key] == null) return ''
    return (rows[i-1]?.[key] != null ? 'L' : 'M') + xy(i, row[key]/props.max)
  }).join(' ')
}
</script>

<style scoped>
.history-radar { container-type: inline-size; }
.legend { display: flex; justify-content: center; gap: 12px; }
.legend button, .axis { border: 0; border-radius: 6px; background: transparent; color: var(--anth-ink); font: inherit; font-size: 13px; padding: 4px; min-height: 0; min-width: 0; cursor: pointer; }
.legend button[aria-pressed="false"], .axis.missing { opacity: .58; }
i { display: inline-block; width: 18px; vertical-align: middle; margin-right: 6px; border-top: 3px solid var(--anth-accent); }
i.average { border-top: 2px dashed var(--accent-cobalt); }
.plot { position: relative; width: min(100%, 560px); margin: auto; }
svg { display: block; width: 100%; overflow: hidden; }
.grid { stroke: var(--anth-rule-strong); stroke-width: 1; fill: none; }
svg .average { stroke: var(--accent-cobalt); fill: var(--accent-cobalt); }
svg .latest { stroke: var(--anth-accent); fill: var(--anth-accent); }
path.average { stroke-dasharray: 5 4; }
path.latest, path.average { stroke-width: 2.3; }
.axis { position: absolute; transform: translate(-50%, -50%); width: 22%; line-height: 1.12; font-size: clamp(10px, 3.15cqi, 15px); overflow-wrap: anywhere; }
.history-radar.is-dense .axis { width: auto; max-width: 24%; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; font-size: 11px; line-height: 1.2; padding: 2px 4px; }
@container (max-width: 340px) {
  .plot { min-width: 0; }
  .axis { padding: 1px; font-size: 10px; }
}
.axis.selected { color: var(--anth-accent-ink); background: var(--anth-accent-soft); }
.tip { position: absolute; left: 50%; top: 50%; z-index: 2; transform: translate(-50%, -50%); display: grid; text-align: center; gap: 3px; width: max-content; max-width: 54%; padding: 9px; border: 1px solid var(--anth-rule); background: var(--anth-surface-raised); border-radius: 12px; box-shadow: var(--anth-shadow-2); font-size: clamp(11px, 3cqi, 14px); pointer-events: none; }
</style>
