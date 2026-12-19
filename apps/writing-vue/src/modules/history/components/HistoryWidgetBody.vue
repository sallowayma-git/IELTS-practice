<template>
  <div v-if="error" class="state" role="alert">
    {{ t('history.widget-failed') }}
    <button type="button" class="btn btn-secondary btn-sm" @click="retry++">{{ t('history.retry') }}</button>
  </div>
  <div v-else-if="loading" class="state" role="status">{{ t('history.loading-practice-history') }}</div>
  <template v-else-if="widget.writing">
    <p v-if="!criteria.length" class="state">{{ t('history.no-writing-scores-available') }}</p>
    <template v-else>
      <small>{{ data.count }} {{ t('history.attempts') }}</small>
      <HistoryRadar v-if="widget.id === 'writing-radar'" :rows="criteria" />
      <table v-else class="table">
        <thead><tr><th>{{ t('history.criterion') }}</th><th>{{ t('history.latest') }}</th>
          <th>{{ t('history.average') }}</th><th>{{ t('history.difference') }}</th></tr></thead>
        <tbody><tr v-for="row in criteria" :key="row.key">
          <th scope="row">{{ row.label }}</th><td>{{ row.latest.toFixed(1) }}</td><td>{{ row.average.toFixed(1) }}</td>
          <td>{{ row.latest - row.average >= .05 ? '+' : '' }}{{ (row.latest - row.average).toFixed(1) }}</td>
        </tr></tbody>
      </table>
    </template>
  </template>
  <div v-else-if="widget.id === 'score-trends'" class="history-score-grid" :class="{ 'history-score-grid--wide': widget.width === 'wide' }">
    <section v-for="{ subject, series } in charts" :key="subject" :data-trend-scale="subject" class="history-score-series">
      <header><h4 class="history-score-series__title"><span class="history-score-series__dot" :data-subject="subject"></span>{{ ACTIVITIES[subject].trend.title }}</h4>
        <small v-if="series">{{ t(series.total > series.data.length ? 'history.last-attempts' : 'history.total-attempts', { p0: series.data.length }) }}</small>
      </header>
      <LineChart v-if="series" :history-data="series.data" :min-score="series.minScore" :max-score="series.maxScore"
        :grid-lines="series.gridLines" :score-prefix="series.scorePrefix" :score-suffix="series.scoreSuffix"
        :axis-label-decimals="series.axisLabelDecimals" compact :plot-height="190" :point-limit="limit" />
      <p v-else class="state">{{ t('history.no-scores-in-this-range') }}</p>
    </section>
  </div>
  <HistoryReviewWidget v-else-if="widget.review" :kind="widget.id" :records="widget.id === 'practice-rhythm' ? [] : data"
    :daily="widget.id === 'practice-rhythm' ? data : []" />
  <HistoryInsights v-else-if="widget.insight" :widget="widget" :items="items" @update="$emit('update', $event)" />
  <HistoryQuestionChart v-else :activity="widget.activity" :items="items" :metric="widget.metric"
    :chart="widget.id === 'question-mix' ? 'donut' : 'radar'" />
</template>

<script setup>
import { computed, defineAsyncComponent, ref, shallowRef, watch } from 'vue'
import { t } from '@/i18n/index.js'
import { ACTIVITIES, buildTrendSeries } from '../records.js'
import { fetchWidget, questionGroups, requestFor } from '../widgetData.js'
import { usePracticeClock } from '@/composables/usePracticeClock.js'

const LineChart = defineAsyncComponent(() => import('@/components/LineChart.vue'))
const HistoryReviewWidget = defineAsyncComponent(() => import('./HistoryReviewWidget.vue'))
const HistoryRadar = defineAsyncComponent(() => import('./HistoryRadar.vue'))
const HistoryQuestionChart = defineAsyncComponent(() => import('./HistoryQuestionChart.vue'))
const HistoryInsights = defineAsyncComponent(() => import('./HistoryInsights.vue'))
const props = defineProps({ widget: Object, filters: Object, limit: Number, cache: Object, revision: Number })
const emit = defineEmits(['update', 'kinds'])
const data = shallowRef([])
const loading = ref(true)
const error = ref(false)
const retry = ref(0)
const { today } = usePracticeClock()
const request = computed(() => requestFor(props.widget, props.filters, today.value))
watch([() => JSON.stringify(request.value), () => props.revision, retry], async ([keyText], previous, cleanup) => {
  let active = true
  cleanup(() => { active = false })
  loading.value = error.value || !previous || previous[0] !== keyText || !data.value
  error.value = false
  const key = request.value
  try {
    const result = await props.cache.get(key, () => fetchWidget(key, props.cache))
    if (active) data.value = result
  } catch {
    if (active) error.value = true
  } finally {
    if (active) loading.value = false
  }
}, { immediate: true })

const items = computed(() => ['questions', 'revisions'].includes(request.value[0]) ? questionGroups(data.value, props.widget.activity) : data.value)
const kindList = computed(() =>
  props.widget.insight && !['passages', 'hours', 'stability'].includes(props.widget.id)
    ? items.value.map(({ kind, label }) => ({ kind, label }))
    : []
)
watch(kindList, (list) => emit('kinds', list), { immediate: true })
const charts = computed(() => {
  const series = buildTrendSeries(data.value, props.limit)
  return props.widget.activities.map(subject => {
    const chart = series.find(row => row.key === subject)
    return { subject, series: chart && { ...chart, total: data.value.find(row => row.activity === subject)?.total } }
  })
})
const criteria = computed(() => {
  const { count, latest, average } = data.value || {}
  if (!count || !latest?.score || !average) return []
  const task = { task1: 'task-achievement', task2: 'task-response' }[request.value[1]] || 'task-performance'
  return [['taskResponse', task], ['coherence', 'coherence-and-cohesion'], ['lexical', 'lexical-resource'],
    ['grammar', 'grammatical-range-and-accuracy']].map(([key, label]) => ({
    key, label: t('history.' + label), latest: Number(latest.score[key]), average: Number(average[key])
  }))
})
</script>

<style scoped>
.state { min-height: 10rem; display: grid; place-content: center; gap: 10px; color: var(--anth-ink-muted); text-align: center; }
small { color: var(--anth-ink-muted); }
header { display: flex; align-items: center; justify-content: space-between; flex-wrap: wrap; }
h4 { margin: 0; }
.table { table-layout: fixed; overflow-wrap: anywhere; }
.table th:first-child { width: 40%; }
.history-score-grid { display: grid; gap: var(--anth-space-3); }
.history-score-grid--wide { grid-template-columns: repeat(2, minmax(0, 1fr)); }
.history-score-series {
  min-width: 0;
  padding: var(--anth-space-3) var(--anth-space-4);
  border: var(--border-width-thin) solid var(--border-ink);
  border-radius: 14px;
  background: var(--bg-surface-raised);
}
.history-score-series:only-child { grid-column: 1 / -1; }
.history-score-series__title { display: inline-flex; align-items: center; gap: 7px; font-weight: 700; }
.history-score-series__dot { width: 9px; height: 9px; border: 1.5px solid var(--border-ink); border-radius: 50%; background: var(--accent-cobalt); flex: none; }
.history-score-series__dot[data-subject="writing"] { background: var(--accent-vermilion); }
.history-score-series__dot[data-subject="listening"] { background: var(--accent-grass); }
@media (max-width: 740px) { .history-score-grid--wide { grid-template-columns: minmax(0, 1fr); } }
</style>
