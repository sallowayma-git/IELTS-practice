<script setup>
import { computed } from 'vue'
import { formatUiDate, t } from '@/i18n/index.js'
import { TARGET_RETENTION, daysUntilDue, retrievability } from './memoryModel.js'

const props = defineProps({
  review: { type: Object, default: null },
  previous: { type: Object, default: null },
  compact: { type: Boolean, default: false },
  now: { type: Number, default: undefined }
})

const DAY_MS = 86_400_000
const FULL = { w: 320, h: 192, l: 44, r: 12, t: 20, b: 40, steps: 48 }
const MINI = { w: 72, h: 24, l: 3, r: 3, t: 4, b: 4, steps: 24 }
const DAY_STEPS = [1, 2, 5, 10, 20, 30, 60, 90]
const percent = value => Math.round(value * 100)
const shortDate = ms => formatUiDate(ms, { month: 'numeric', day: 'numeric' })
const size = computed(() => (props.compact ? MINI : FULL))

// Days are counted from the earliest review drawn: the previous one when
// comparing, otherwise the last one.
const model = computed(() => {
  const { review } = props
  if (!review) return null
  const now = props.now ?? Date.now()
  const last = Date.parse(review.lastReviewedAt)
  const earlier = !props.compact && props.previous && Date.parse(props.previous.lastReviewedAt) < last
  const previous = earlier ? props.previous : null
  const base = previous ? Date.parse(previous.lastReviewedAt) : last
  const day = ms => (ms - base) / DAY_MS
  const start = day(last)
  const dueAt = Date.parse(review.dueAt)
  const dueX = Math.max(start, day(dueAt))
  const nowX = Math.max(start, day(now))
  const end = start + Math.max(2, Math.ceil((Math.max(dueX, nowX) - start) * 1.3))
  const lowest = Math.min(
    retrievability(review.stability, end - start),
    previous ? retrievability(previous.stability, start) : 1
  )
  const floor = Math.min(0.8, Math.max(0, Math.floor((lowest - 0.01) * 10) / 10))
  return { review, previous, now, start, dueAt, dueX, nowX, end, floor, nowP: retrievability(review.stability, nowX - start) }
})

const chart = computed(() => {
  const m = model.value
  if (!m) return null
  const s = size.value
  const plotW = s.w - s.l - s.r
  const plotH = s.h - s.t - s.b
  const X = d => s.l + (d / m.end) * plotW
  const Y = p => s.t + (1 - (p - m.floor) / (1 - m.floor)) * plotH
  const trace = (stability, from, to, origin) => Array.from({ length: s.steps + 1 }, (_, i) => {
    const d = from + ((to - from) * i) / s.steps
    return `${i ? 'L' : 'M'}${X(d).toFixed(1)} ${Y(retrievability(stability, d - origin)).toFixed(1)}`
  }).join('')

  const { review, previous } = m
  const dueP = retrievability(review.stability, m.dueX - m.start)
  const step = DAY_STEPS.find(candidate => m.end / candidate <= 6) ?? Math.ceil(m.end / 6)
  const xTicks = Array.from({ length: Math.floor(m.end / step) + 1 }, (_, i) => ({ value: i * step, x: X(i * step) }))
  const yValues = [1, TARGET_RETENTION, ...(m.floor < 0.5 ? [0.5] : []), m.floor]
  return {
    past: trace(review.stability, m.start, m.nowX, m.start),
    future: trace(review.stability, m.nowX, m.end, m.start),
    before: previous ? trace(previous.stability, 0, m.start, 0) : '',
    jump: previous
      ? `M${X(m.start).toFixed(1)} ${Y(retrievability(previous.stability, m.start)).toFixed(1)}V${Y(1).toFixed(1)}`
      : '',
    now: { x: X(m.nowX), y: Y(m.nowP) },
    due: { x: X(m.dueX), y: Y(dueP) },
    start: X(m.start),
    line: Y(TARGET_RETENTION),
    top: s.t,
    bottom: s.t + plotH,
    left: s.l,
    right: s.w - s.r,
    xTicks,
    yTicks: yValues.map(value => ({ value, y: Y(value) }))
  }
})

// The label sits above-right of the point, or below-left near the right edge.
const nowLabel = computed(() => {
  const { x, y } = chart.value.now
  const flip = x > FULL.w * 0.62
  return { x: flip ? x - 8 : x + 8, y: flip ? y + 16 : y - 8, anchor: flip ? 'end' : 'start' }
})

const dueDate = computed(() => shortDate(model.value.dueAt))
const dueLabelX = computed(() => Math.min(FULL.w - 34, Math.max(FULL.l + 24, chart.value.due.x)))
const label = computed(() => {
  const m = model.value
  if (!m) return ''
  const pct = percent(m.nowP)
  const days = daysUntilDue(m.review, m.now)
  if (days > 0) return t('memory.curve-aria-later', { pct, days })
  return days === 0 ? t('memory.curve-aria-today', { pct }) : t('memory.curve-aria-overdue', { pct, days: -days })
})
</script>

<template>
  <p v-if="!model" class="memory-curve-empty">{{ t('memory.curve-empty') }}</p>

  <svg
    v-else-if="compact"
    class="memory-curve-mini"
    :viewBox="`0 0 ${MINI.w} ${MINI.h}`"
    role="img"
    :aria-label="label"
  >
    <line class="memory-curve__target" :x1="chart.left" :x2="chart.right" :y1="chart.line" :y2="chart.line" />
    <path class="memory-curve__past" :d="chart.past" />
    <path class="memory-curve__future" :d="chart.future" />
    <circle class="memory-curve__now" :cx="chart.now.x" :cy="chart.now.y" r="2.6" />
  </svg>

  <figure v-else class="memory-curve">
    <p class="memory-curve__title">{{ t('memory.axis-y') }}</p>
    <svg :viewBox="`0 0 ${FULL.w} ${FULL.h}`" role="img" :aria-label="label">
      <g class="memory-curve__grid">
        <g v-for="tick in chart.yTicks" :key="tick.value">
          <line v-if="tick.value !== TARGET_RETENTION" :x1="chart.left" :x2="chart.right" :y1="tick.y" :y2="tick.y" />
          <text :x="chart.left - 6" :y="tick.y + 4" text-anchor="end">{{ percent(tick.value) }}%</text>
        </g>
        <g v-for="tick in chart.xTicks" :key="tick.value">
          <text :x="tick.x" :y="chart.bottom + 16" text-anchor="middle">{{ t('memory.day-tick', { n: tick.value }) }}</text>
        </g>
      </g>

      <line class="memory-curve__target" :x1="chart.left" :x2="chart.right" :y1="chart.line" :y2="chart.line" />

      <g v-if="model.previous">
        <path class="memory-curve__before" :d="chart.before" />
        <path class="memory-curve__jump" :d="chart.jump" />
      </g>

      <path class="memory-curve__past" :d="chart.past" />
      <path class="memory-curve__future" :d="chart.future" />

      <line class="memory-curve__drop" :x1="chart.due.x" :x2="chart.due.x" :y1="chart.due.y" :y2="chart.bottom" />
      <text class="memory-curve__due-date" :x="dueLabelX" :y="chart.bottom + 32" text-anchor="middle">{{ t('memory.curve-due', { date: dueDate }) }}</text>
      <circle class="memory-curve__due" :cx="chart.due.x" :cy="chart.due.y" r="4.5" />
      <circle class="memory-curve__now" :cx="chart.now.x" :cy="chart.now.y" r="4.5" />
      <text class="memory-curve__now-label" :x="nowLabel.x" :y="nowLabel.y" :text-anchor="nowLabel.anchor">
        {{ t('memory.curve-now', { pct: percent(model.nowP) }) }}
      </text>
    </svg>
  </figure>
</template>

<style scoped>
.memory-curve { margin: 0; max-width: 380px; }
.memory-curve__title { margin: 0; color: var(--anth-ink-soft); font-size: var(--anth-text-small-size, 13px); }
.memory-curve svg { display: block; width: 100%; height: auto; overflow: visible; }

.memory-curve__grid line { stroke: var(--anth-rule); }
.memory-curve__grid text,
.memory-curve__due-date { fill: var(--anth-ink-muted); font-size: 11px; }
.memory-curve__target { stroke: var(--anth-ink-faint); stroke-width: 1; stroke-dasharray: 4 3; }

.memory-curve__past,
.memory-curve__future,
.memory-curve__before,
.memory-curve__jump { fill: none; stroke-linecap: round; stroke-linejoin: round; }
.memory-curve__past { stroke: var(--anth-accent); stroke-width: 2; }
.memory-curve__future { stroke: var(--anth-accent); stroke-width: 2; stroke-dasharray: 5 4; opacity: 0.7; }
.memory-curve__before { stroke: var(--anth-ink-faint); stroke-width: 2; opacity: 0.7; }
.memory-curve__jump { stroke: var(--anth-ink-faint); stroke-width: 1; stroke-dasharray: 2 3; }
.memory-curve__drop { stroke: var(--anth-rule-strong); stroke-dasharray: 2 3; }

.memory-curve__now { fill: var(--anth-accent); stroke: var(--anth-surface-raised); stroke-width: 2; }
.memory-curve__due { fill: var(--anth-surface-raised); stroke: var(--anth-ink-soft); stroke-width: 2; }
.memory-curve__now-label {
  fill: var(--anth-ink);
  font-size: 12px;
  font-weight: 600;
  paint-order: stroke;
  stroke: var(--anth-surface-raised);
  stroke-width: 3px;
}

.memory-curve-mini { display: inline-block; width: 72px; height: 24px; vertical-align: middle; overflow: visible; }
.memory-curve-mini .memory-curve__past,
.memory-curve-mini .memory-curve__future { stroke-width: 1.5; }
.memory-curve-mini .memory-curve__now { stroke-width: 1.5; }

.memory-curve-empty { margin: 0; color: var(--anth-ink-muted); font-size: var(--anth-text-small-size, 13px); }
</style>
