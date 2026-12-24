<script setup>
import { computed, ref } from 'vue'
import { formatUiDate, t } from '@/i18n/index.js'
import { summarizeMemory } from './memoryModel.js'
import { binLabel } from './memoryBins.js'
import { useCompactLayout } from '@/composables/useCompactLayout.js'
import './memory-bins.css'

const props = defineProps({
  reviews: { type: Array, required: true },
  noun: { type: String, default: 'word' },
  activeBin: { type: [String, Number], default: '' },
  now: { type: Number, default: undefined }
})
const emit = defineEmits(['select-bin'])

// Small windows show one summary line; the full view is one press away.
const compact = useCompactLayout()
const expanded = ref(false)

const DAY_MS = 86_400_000
const summary = computed(() => summarizeMemory(props.reviews, props.now))
const binIds = computed(() => (props.noun === 'word' ? [0, 1, 2, 3, 'new'] : [0, 1, 2, 3]))
const bins = computed(() => binIds.value.map(bin => ({ bin, label: binLabel(bin), count: summary.value.bins[bin] })))
const nounLabel = computed(() => t(props.noun === 'word' ? 'memory.noun-word' : 'memory.noun-passage'))

function pick(bin) {
  emit('select-bin', props.activeBin === bin ? '' : bin)
}

// One bar per coming day: x is the slot, the value sits on top of the bar.
const BAR = { w: 32, bar: 18, top: 18, plot: 40, height: 84 }
const week = computed(() => {
  const start = props.now ?? Date.now()
  const peak = Math.max(1, ...summary.value.week)
  return summary.value.week.map((count, index) => {
    const h = Math.round((count / peak) * BAR.plot)
    const date = new Date(start + (index + 1) * DAY_MS)
    return {
      count,
      x: index * BAR.w + (BAR.w - BAR.bar) / 2,
      y: BAR.top + BAR.plot - h,
      h,
      mid: index * BAR.w + BAR.w / 2,
      label: formatUiDate(date, { month: 'numeric', day: 'numeric' })
    }
  })
})
const weekLabel = computed(() => t('memory.week-label', {
  list: week.value.map(day => `${day.label} ${day.count}`).join('，')
}))

// Rounded at the top only: bars sit on the baseline.
function barPath({ x, y, h }) {
  const r = Math.min(4, h)
  return `M${x} ${y + h}V${y + r}Q${x} ${y} ${x + r} ${y}H${x + BAR.bar - r}Q${x + BAR.bar} ${y} ${x + BAR.bar} ${y + r}V${y + h}Z`
}
</script>

<template>
  <section class="memory-overview" :class="{ 'is-line': compact && !expanded }" :aria-label="t('memory.overview')">
    <div v-if="compact && !expanded" class="memory-overview__line">
      <div class="memory-overview__chips" role="group" :aria-label="t('memory.bins-label')">
        <button type="button" class="memory-overview__chip" :aria-pressed="activeBin === 'due' ? 'true' : 'false'" @click="pick('due')">
          {{ t('memory.due-today') }} <strong>{{ summary.due }}</strong>
        </button>
        <button v-for="item in bins" :key="item.bin" type="button" class="memory-overview__chip" :data-memory-bin="item.bin"
          :aria-pressed="activeBin === item.bin ? 'true' : 'false'" @click="pick(item.bin)">
          {{ item.label }} <strong>{{ item.count }}</strong>
        </button>
      </div>
      <button v-if="activeBin !== ''" type="button" class="btn btn-ghost btn-sm" data-memory-clear @click="emit('select-bin', '')">{{ t('memory.clear-filter') }}</button>
      <button type="button" class="btn btn-ghost btn-sm" data-memory-expand aria-expanded="false" @click="expanded = true">{{ t('memory.expand') }}</button>
    </div>

    <template v-else>
    <button v-if="compact" type="button" class="btn btn-ghost btn-sm memory-overview__fold" data-memory-expand aria-expanded="true" @click="expanded = false">{{ t('memory.collapse') }}</button>
    <div class="memory-overview__top">
      <button
        type="button"
        class="memory-overview__due"
        :aria-pressed="activeBin === 'due' ? 'true' : 'false'"
        @click="pick('due')"
      >
        <strong class="memory-overview__due-count">{{ summary.due }}</strong>
        <span class="memory-overview__due-name">{{ t('memory.due-today') }}</span>
        <span class="memory-overview__due-note">{{ t('memory.due-note') }}</span>
      </button>

      <figure class="memory-overview__week">
        <figcaption>{{ t('memory.week-title') }}</figcaption>
        <svg :viewBox="`0 0 ${BAR.w * 7} ${BAR.height}`" role="img" :aria-label="weekLabel">
          <line class="memory-overview__base" x1="0" :x2="BAR.w * 7" :y1="BAR.top + BAR.plot" :y2="BAR.top + BAR.plot" />
          <g v-for="day in week" :key="day.mid">
            <path v-if="day.h > 0" class="memory-overview__column" :d="barPath(day)">
              <title>{{ day.label }} · {{ day.count }}</title>
            </path>
            <text class="memory-overview__value" :x="day.mid" :y="day.y - 4" text-anchor="middle">{{ day.count }}</text>
            <text class="memory-overview__day" :x="day.mid" :y="BAR.height - 6" text-anchor="middle">{{ day.label }}</text>
          </g>
        </svg>
      </figure>
    </div>

    <div class="memory-overview__bins" role="group" :aria-label="t('memory.bins-label')">
      <button
        v-for="item in bins"
        :key="item.bin"
        type="button"
        class="memory-overview__bin"
        :data-memory-bin="item.bin"
        :style="{ flexGrow: item.count }"
        :aria-pressed="activeBin === item.bin ? 'true' : 'false'"
        @click="pick(item.bin)"
      >
        <span class="memory-overview__bin-name">{{ item.label }}</span>
        <strong class="memory-overview__bin-count">{{ item.count }}</strong>
      </button>
    </div>

    <details class="memory-overview__how">
      <summary>{{ t('memory.how-title') }}</summary>
      <ul>
        <li>{{ t('memory.how-curve', { noun: nounLabel }) }}</li>
        <li>{{ t('memory.how-forgot') }}</li>
        <li>{{ t('memory.how-vague') }}</li>
        <li>{{ t('memory.how-good') }}</li>
        <li>{{ t('memory.how-once') }}</li>
        <li>{{ t('memory.how-max') }}</li>
      </ul>
    </details>
    </template>
  </section>
</template>

<style scoped>
.memory-overview {
  display: grid;
  gap: var(--anth-space-3);
  min-width: 0;
  padding: var(--anth-space-4);
  border: 1px solid var(--anth-card-border);
  border-radius: var(--anth-radius-card, 12px);
  background: var(--anth-surface-raised);
  box-shadow: var(--anth-shadow-1);
}

.memory-overview__top {
  display: grid;
  grid-template-columns: minmax(150px, 190px) minmax(0, 1fr);
  gap: var(--anth-space-4);
  align-items: stretch;
}

.memory-overview button {
  font: inherit;
  color: var(--anth-ink);
  cursor: pointer;
}

.memory-overview button:focus-visible,
.memory-overview summary:focus-visible {
  outline: 2px solid var(--anth-accent);
  outline-offset: 2px;
}

.memory-overview__due {
  display: grid;
  align-content: center;
  gap: 2px;
  min-height: 88px;
  padding: var(--anth-space-3) var(--anth-space-4);
  border: 1px solid var(--anth-rule);
  border-radius: var(--anth-radius-card, 12px);
  background: var(--anth-surface);
  text-align: left;
}

.memory-overview__due-count {
  font-family: var(--anth-font-serif);
  font-size: var(--anth-text-stat-size, 30px);
  line-height: 1.1;
  color: var(--anth-accent-ink);
  font-variant-numeric: tabular-nums;
}

.memory-overview__due-name { font-weight: var(--anth-weight-semibold); }
.memory-overview__due-note { color: var(--anth-ink-muted); font-size: var(--anth-text-small-size, 13px); }

.memory-overview__week { margin: 0; min-width: 0; }
.memory-overview__week figcaption {
  margin-bottom: var(--anth-space-1);
  color: var(--anth-ink-muted);
  font-size: var(--anth-text-small-size, 13px);
}
.memory-overview__week svg { display: block; width: 100%; max-width: 300px; height: auto; }
.memory-overview__base { stroke: var(--anth-rule-strong); stroke-width: 1; }
.memory-overview__column { fill: var(--anth-accent); }
.memory-overview__value { fill: var(--anth-ink); font-size: 11px; font-weight: 600; font-variant-numeric: tabular-nums; }
.memory-overview__day { fill: var(--anth-ink-muted); font-size: 10px; }

/* The buttons are the chart: each one is as wide as its share. */
.memory-overview__bins {
  display: flex;
  flex-wrap: wrap;
  gap: var(--anth-space-1);
}

.memory-overview__bin {
  display: grid;
  flex: 0 1 92px;
  gap: 2px;
  min-height: 56px;
  padding: var(--anth-space-2) var(--anth-space-3);
  border: 1px solid transparent;
  border-radius: var(--anth-radius-control, 10px);
  background: color-mix(in srgb, var(--bin) 22%, var(--anth-surface-raised));
  text-align: left;
}

.memory-overview__bin-name { font-size: var(--anth-text-small-size, 13px); }
.memory-overview__bin-count { font-variant-numeric: tabular-nums; }

.memory-overview__due[aria-pressed='true'],
.memory-overview__bin[aria-pressed='true'] {
  border-color: var(--anth-ink);
  box-shadow: 0 0 0 1px var(--anth-ink);
}

.memory-overview__how summary {
  cursor: pointer;
  min-height: 32px;
  color: var(--anth-ink-soft);
  font-weight: var(--anth-weight-medium);
}
.memory-overview__how ul {
  display: grid;
  gap: var(--anth-space-1);
  margin: var(--anth-space-2) 0 0;
  padding-left: 1.25em;
  color: var(--anth-ink-soft);
  font-size: var(--anth-text-small-size, 13px);
  line-height: 1.6;
}

.memory-overview.is-line { padding: 0; border: 0; background: none; box-shadow: none; }
.memory-overview__line { display: flex; align-items: center; gap: var(--anth-space-1); min-width: 0; }
.memory-overview__chips { display: flex; flex: 1 1 auto; gap: var(--anth-space-1); min-width: 0; overflow-x: auto; }
.memory-overview__chip {
  flex: none;
  min-height: 36px;
  padding: 0 var(--anth-space-3);
  border: 1px solid var(--anth-rule);
  border-radius: var(--anth-radius-control, 10px);
  background: color-mix(in srgb, var(--bin, var(--anth-surface)) 22%, var(--anth-surface-raised));
  font-size: var(--anth-text-small-size, 13px);
  white-space: nowrap;
}
.memory-overview__chip strong { font-variant-numeric: tabular-nums; }
.memory-overview button.memory-overview__chip:focus-visible { outline-offset: -2px; }
.memory-overview__chip[aria-pressed='true'] { border-color: var(--anth-ink); box-shadow: inset 0 0 0 1px var(--anth-ink); }
.memory-overview__fold { justify-self: end; }

@media (pointer: coarse) {
  .memory-overview__chip { min-height: 44px; }
}

@media (max-width: 640px) {
  .memory-overview__top { grid-template-columns: minmax(0, 1fr); }
  .memory-overview__due { min-height: 72px; }
}
</style>
