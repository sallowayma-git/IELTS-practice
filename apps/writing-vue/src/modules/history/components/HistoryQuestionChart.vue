<template>
  <p v-if="chart === 'donut' && !items.length" class="question-chart__empty">{{ t('history.graded-question-types-will-appear-here') }}</p>
  <p v-else-if="chart === 'donut' && !totalWrong" class="question-chart__empty">{{ t('history.no-mistakes-in-the-question-types') }}</p>
  <div v-else class="question-chart">
    <svg v-if="chart === 'donut'" viewBox="0 0 200 200" aria-hidden="true">
      <circle cx="100" cy="100" r="75" class="question-chart__track" />
      <circle v-for="item in segments" :key="item.kind" cx="100" cy="100" r="75" pathLength="100"
        :stroke="item.color" :stroke-dasharray="`${item.share} ${100 - item.share}`" :stroke-dashoffset="-item.offset"
        transform="rotate(-90 100 100)" class="question-chart__arc" />
      <text x="100" y="96" class="question-chart__count">{{ totalWrong }}</text>
      <text x="100" y="117" class="question-chart__unit">{{ t('history.incorrect-answers') }}</text>
    </svg>
    <svg v-else viewBox="0 0 200 200" aria-hidden="true">
      <polygon v-for="step in [1/3, 2/3, 1]" :key="step" :points="polygon(axes.map(() => step))" class="question-chart__grid" />
      <line v-for="(item, index) in axes" :key="item.kind" x1="100" y1="100"
        :x2="point(index, 1)[0]" :y2="point(index, 1)[1]" class="question-chart__grid" />
      <polygon v-if="fullySampled" :points="polygon(axes.map(item => valueOf(item) / scale))" class="question-chart__area" />
      <path v-else :d="observedPath" class="question-chart__trace" />
      <circle v-for="point in observedPoints" :key="point.index" :cx="point.x" :cy="point.y" r="2.5" class="question-chart__point" />
      <text v-for="(item, index) in axes" :key="item.kind" :x="point(index, 1.16)[0]"
        :y="point(index, 1.16)[1]" :class="{ 'is-unsampled': !assessed(item) }"
        class="question-chart__label">{{ index + 1 }}</text>
    </svg>

    <div class="question-chart__legend">
      <table class="table">
        <thead><tr><th scope="col">{{ t('history.question-type') }}</th><th scope="col" class="num">{{ metricLabel }}</th><th scope="col" class="num">{{ chart === 'donut' ? t('history.share') : t('history.sample') }}</th></tr></thead>
        <tbody>
          <tr v-for="(item, index) in visibleRows" :key="item.kind">
            <th scope="row">
              <i v-if="chart === 'donut'" :style="{ backgroundColor: item.color }" aria-hidden="true" />
              <span v-else-if="index < axes.length">{{ index + 1 }}. </span>{{ item.label }}
            </th>
            <td class="num"><span v-if="chart === 'radar' && !assessed(item)" :aria-label="t('history.no-sample')">—</span><template v-else>{{ formatValue(item) }}</template></td>
            <td class="num">{{ chart === 'donut' ? (item.share < 1 ? '<1%' : Math.round(item.share) + '%') : item.correct + item.wrong }}</td>
          </tr>
        </tbody>
      </table>
      <p class="question-chart__note">{{ note }}</p>
    </div>
  </div>
</template>

<script setup>
import { t } from '../../../i18n/index.js'
import { computed } from 'vue'
import { QUESTION_KIND_LABELS } from '@/modules/practice-reading/readingTags.js'
import { LISTENING_KIND_LABELS } from '@/modules/practice-listening/listeningTags.js'

const props = defineProps({
  items: { type: Array, required: true },
  activity: { type: String, required: true },
  chart: { type: String, required: true },
  metric: { type: String, default: 'wrong' }
})

const COLORS = ['#b34729', '#286b52', '#43668b', '#8e661d', '#755785', '#7c766c']
const assessed = item => item.correct + item.wrong
const totalWrong = computed(() => props.items.reduce((sum, item) => sum + item.wrong, 0))
const READING_KIND_ALIASES = {
  tfng: 'judgement', yng: 'judgement', ynng: 'judgement',
  true_false_not_given: 'judgement', yes_no_not_given: 'judgement',
  matching_headings: 'heading_match', matching_information: 'paragraph_match',
  classification: 'matching', matching_features: 'matching', matching_sentence_endings: 'matching',
  short_answer: 'completion'
}
const LISTENING_KIND_ALIASES = { note_completion: 'notes_completion', diagram_label_completion: 'diagram_completion' }

const radarRows = computed(() => {
  const listening = props.activity === 'listening'
  const labels = listening ? LISTENING_KIND_LABELS : QUESTION_KIND_LABELS
  const rows = new Map(Object.entries(labels).map(([kind, label]) => [kind, { kind, label, correct: 0, wrong: 0 }]))
  const other = { kind: 'unmapped', label: t('history.unclassified-questions'), correct: 0, wrong: 0 }
  for (const item of props.items) {
    const kind = listening
      ? (LISTENING_KIND_ALIASES[item.kind] || item.kind)
      : (READING_KIND_ALIASES[item.kind] || (item.kind.endsWith('_completion') ? 'completion' : item.kind))
    const row = rows.get(kind) || other
    row.correct += item.correct
    row.wrong += item.wrong
  }
  return { axes: [...rows.values()], other }
})
const axes = computed(() => radarRows.value.axes)
const fullySampled = computed(() => axes.value.every(assessed))
const observedPoints = computed(() => axes.value.flatMap((item, index) => {
  if (!assessed(item)) return []
  const [x, y] = point(index, valueOf(item) / scale.value)
  return [{ index, x, y }]
}))
const observedPath = computed(() => {
  const points = new Map(observedPoints.value.map(item => [item.index, item]))
  return observedPoints.value.map(({ index, x, y }) => {
    const next = points.get((index + 1) % axes.value.length)
    return next ? `M ${x} ${y} L ${next.x} ${next.y}` : ''
  }).join(' ')
})
const segments = computed(() => {
  if (!totalWrong.value) return []
  const ordered = props.items.filter(item => item.wrong > 0).sort((a, b) => b.wrong - a.wrong)
  const top = ordered.slice(0, 5)
  const other = ordered.slice(5).reduce((sum, item) => sum + item.wrong, 0)
  if (other) top.push({ kind: 'other-kinds', label: t('history.other-question-types'), wrong: other })
  let offset = 0
  return top.map((item, index) => {
    const share = item.wrong * 100 / totalWrong.value
    const result = { ...item, share, offset, color: COLORS[index] }
    offset += share
    return result
  })
})
const visibleRows = computed(() => {
  if (props.chart === 'donut') return segments.value
  const { other } = radarRows.value
  return assessed(other) ? [...axes.value, other] : axes.value
})
const metricLabel = computed(() => ({ wrong: t('history.incorrect'), correct: t('history.correct'), accuracy: t('reading.accuracy') }[props.metric] || t('history.incorrect')))
const scale = computed(() => props.metric === 'accuracy' ? 100 : Math.max(3, ...axes.value.map(item => valueOf(item))))
const note = computed(() => {
  if (props.chart === 'donut') return t('history.based-on-graded-practice-records')
  const outer = props.metric === 'accuracy'
    ? t('history.outer-ring', { p0: scale.value, p1: '%' })
    : t('history.outer-ring-count', { count: scale.value })
  return fullySampled.value ? outer : t('history.means-there-is-no-sample', { p0: (outer) })
})

function valueOf(item) {
  if (props.metric === 'accuracy') return assessed(item) ? item.correct * 100 / assessed(item) : 0
  return props.metric === 'correct' ? item.correct : item.wrong
}
function formatValue(item) {
  if (props.chart === 'donut') return item.wrong
  return props.metric === 'accuracy' ? `${Math.round(valueOf(item))}%` : valueOf(item)
}
function point(index, fraction) {
  const angle = index * 2 * Math.PI / axes.value.length - Math.PI / 2
  return [100 + 72 * fraction * Math.cos(angle), 100 + 72 * fraction * Math.sin(angle)]
}
function polygon(fractions) {
  return fractions.map((fraction, index) => point(index, fraction).join(',')).join(' ')
}
</script>

<style scoped>
.question-chart { display: flex; flex-wrap: wrap; align-items: center; gap: var(--anth-space-3); }
.question-chart svg { flex: 1 1 10rem; width: min(100%, 14rem); max-width: 14rem; margin-inline: auto; }
.question-chart__legend { flex: 1 1 13rem; min-width: 0; }
.question-chart__legend .table { table-layout: auto; }
.question-chart__grid { fill: none; stroke: var(--anth-rule); }
.question-chart__track, .question-chart__arc { fill: none; stroke-width: 20; }
.question-chart__track { stroke: var(--anth-rule); }
.question-chart__area { fill: var(--anth-accent); fill-opacity: .14; stroke: var(--anth-accent); stroke-width: 2; }
.question-chart__trace { fill: none; stroke: var(--anth-accent); stroke-width: 2; }
.question-chart__point { fill: var(--anth-accent); }
.question-chart svg text { text-anchor: middle; dominant-baseline: middle; fill: var(--anth-ink); }
.question-chart svg text.is-unsampled { fill: var(--anth-ink-muted); }
.question-chart__count { font-size: 30px; font-weight: var(--anth-weight-semibold); }
.question-chart__unit, .question-chart__label { font-size: 12px; }
.question-chart i { display: inline-block; margin-right: .4rem; width: .55rem; height: .55rem; border-radius: 50%; }
.question-chart__empty, .question-chart__note { color: var(--anth-ink-muted); font-size: var(--anth-text-small-size); }
.question-chart__empty { display: grid; place-items: center; min-height: 9rem; margin: 0; text-align: center; }
.question-chart__note { margin: var(--anth-space-2) 0 0; }
</style>
