<template>
  <p v-if="!items.length" class="question-chart__empty">{{ t('history.graded-question-types-will-appear-here') }}</p>
  <template v-else-if="chart === 'radar'">
    <HistoryRadar :rows="axes" :max="scale" :unit="metric === 'accuracy' ? '%' : ''" />
    <p class="question-chart__note">{{ t('history.radar-note') }}</p>
  </template>
  <p v-else-if="!totalWrong" class="question-chart__empty">{{ t('history.no-mistakes-in-the-question-types') }}</p>
  <div v-else class="question-chart">
    <svg viewBox="0 0 200 200" aria-hidden="true">
      <circle cx="100" cy="100" r="75" class="question-chart__track" />
      <circle v-for="item in segments" :key="item.kind" cx="100" cy="100" r="75" pathLength="100"
        :stroke="item.color" :stroke-dasharray="`${item.share} ${100 - item.share}`" :stroke-dashoffset="-item.offset"
        transform="rotate(-90 100 100)" class="question-chart__arc" />
      <text x="100" y="96" class="question-chart__count">{{ totalWrong }}</text>
      <text x="100" y="117" class="question-chart__unit">{{ t('history.incorrect-answers') }}</text>
    </svg>
    <div class="question-chart__legend">
      <table class="table">
        <thead><tr><th scope="col">{{ t('history.question-type') }}</th><th>{{ t('history.incorrect') }}</th><th>{{ t('history.share') }}</th></tr></thead>
        <tbody><tr v-for="item in segments" :key="item.kind">
          <th scope="row"><i :style="{ backgroundColor: item.color }"></i>{{ item.label }}</th>
          <td>{{ item.wrong }}</td><td>{{ item.share < 1 ? '<1%' : Math.round(item.share) + '%' }}</td>
        </tr></tbody>
      </table>
      <p class="question-chart__note">{{ t('history.based-on-graded-practice-records') }}</p>
    </div>
  </div>
</template>

<script setup>
import { t } from '../../../i18n/index.js'
import { computed } from 'vue'
import HistoryRadar from './HistoryRadar.vue'
import { QUESTION_KIND_LABELS } from '@/modules/practice-reading/readingTags.js'
import { LISTENING_KIND_LABELS } from '@/modules/practice-listening/listeningTags.js'

const props = defineProps({
  items: { type: Array, required: true },
  activity: { type: String, required: true },
  chart: { type: String, required: true },
  metric: { type: String, default: 'wrong' }
})

const COLORS = ['var(--anth-accent)', 'var(--accent-grass)', 'var(--accent-cobalt)', 'var(--anth-warning)', 'var(--anth-info)', 'var(--anth-ink-muted)']
const totalWrong = computed(() => props.items.reduce((sum, item) => sum + item.wrong, 0))
const axes = computed(() => {
  const labels = props.activity === 'listening' ? LISTENING_KIND_LABELS : QUESTION_KIND_LABELS
  const rows = new Map(props.items.map(item => [item.kind, item]))
  const entries = Object.entries(labels)
  for (const key of rows.keys()) {
    if (!Object.hasOwn(labels, key)) entries.push([key, t('history.unclassified-questions')])
  }
  const result = entries.map(([key, label]) => {
    const item = rows.get(key)
    if (!item) return { key, label, latest: null, average: null }
    const n = item.correct + item.wrong
    const rate = (correct, total, attempts) => props.metric === 'accuracy'
      ? correct * 100 / total : (props.metric === 'wrong' ? total - correct : correct) / attempts
    return { key, label, latest: rate(item.latestCorrect, item.latestCount, 1), average: rate(item.correct, n, item.attempts) }
  })
  return result
})
const scale = computed(() => props.metric === 'accuracy' ? 100 : Math.max(1, ...axes.value.flatMap(row => [row.latest, row.average])))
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
</script>

<style scoped>
.question-chart { display: flex; flex-wrap: wrap; align-items: center; gap: var(--anth-space-3); }
.question-chart svg { flex: 1 1 10rem; width: min(100%, 14rem); max-width: 14rem; margin-inline: auto; }
.question-chart__legend { flex: 1 1 13rem; min-width: 0; }
.question-chart__legend .table { table-layout: auto; }
.question-chart__track, .question-chart__arc { fill: none; stroke-width: 20; }
.question-chart__track { stroke: var(--anth-rule); }
.question-chart svg text { text-anchor: middle; dominant-baseline: middle; fill: var(--anth-ink); }
.question-chart__count { font-size: 30px; font-weight: var(--anth-weight-semibold); }
.question-chart__unit, .question-chart__label { font-size: 12px; }
.question-chart i { display: inline-block; margin-right: .4rem; width: .55rem; height: .55rem; border-radius: 50%; }
.question-chart__empty, .question-chart__note { color: var(--anth-ink-muted); font-size: var(--anth-text-small-size); }
.question-chart__empty { display: grid; place-items: center; min-height: 9rem; margin: 0; text-align: center; }
.question-chart__note { margin: var(--anth-space-2) 0 0; }
</style>
