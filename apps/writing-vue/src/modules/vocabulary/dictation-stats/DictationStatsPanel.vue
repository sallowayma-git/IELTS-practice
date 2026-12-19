<script setup>
import { computed, onMounted, ref, watch } from 'vue'
import { t, formatUiNumber } from '@/i18n/index.js'
import { loadVocabDictationStats } from '@/api/vocab-dictation-repository.js'
import { useTauriPreferences } from '@/composables/useTauriPreferences.js'
import { usePracticeClock } from '@/composables/usePracticeClock.js'
import DictationStatsBarChart from './DictationStatsBarChart.vue'
import {
  RANGE_OPTIONS, RANGE_PREF_KEY, normalizeRange, relativeDayLabel,
  buildKpis, buildLearningSeries, buildMinutesSeries, buildModeRows, todayDue, isEmptyStats
} from './statsView.js'

const emit = defineEmits(['open-mistakes', 'start-review'])

const prefs = useTauriPreferences([RANGE_PREF_KEY])
const range = ref(normalizeRange(prefs.get(RANGE_PREF_KEY, 7)))
const stats = ref(null)
const loading = ref(false)
const failed = ref(false)
const { today: calendarDay } = usePracticeClock()
const today = computed(() => stats.value?.today?.date || calendarDay.value)
let seq = 0

const kpis = computed(() => buildKpis(stats.value))
const dueToday = computed(() => todayDue(stats.value, today.value))
const empty = computed(() => isEmptyStats(stats.value))
const modes = computed(() => buildModeRows(stats.value))

function dayText(date) {
  const { key, text, n } = relativeDayLabel(date, today.value)
  return key ? t(key, { n }) : text
}

const learningBars = computed(() => buildLearningSeries(stats.value, today.value).map(b => ({
  ...b, label: dayText(b.date), values: { learned: b.learned, reviewed: b.reviewed, due: b.due }
})))
const minuteBars = computed(() => buildMinutesSeries(stats.value, today.value).map(b => ({
  ...b, label: dayText(b.date), values: { minutes: b.minutes }
})))

const learningStacks = computed(() => [
  { key: 'learned', label: t('dictation-stats.series-learned'), color: 'var(--anth-accent)' },
  { key: 'reviewed', label: t('dictation-stats.series-reviewed'), color: 'var(--anth-success)' },
  { key: 'due', label: t('dictation-stats.series-due'), color: 'var(--anth-rule-strong)' }
])
const minuteStacks = computed(() => [{ key: 'minutes', label: t('dictation-stats.series-minutes'), color: 'var(--anth-accent)' }])

const learningTip = bar => t('dictation-stats.tooltip-learning', { day: bar.label, ...bar.values })
const minutesTip = bar => t('dictation-stats.tooltip-minutes', { day: bar.label, minutes: bar.values.minutes })

async function load() {
  const my = ++seq
  loading.value = true
  failed.value = false
  try {
    const next = await loadVocabDictationStats({ days: range.value })
    if (my !== seq) return
    stats.value = next
  } catch {
    if (my === seq) failed.value = true
  } finally {
    if (my === seq) loading.value = false
  }
}

function changeRange(event) {
  range.value = normalizeRange(event.target.value)
  prefs.set(RANGE_PREF_KEY, range.value)
  load()
}

watch(calendarDay, load)
onMounted(async () => {
  await prefs.hydrate()
  range.value = normalizeRange(prefs.get(RANGE_PREF_KEY, range.value))
  load()
})
</script>

<template>
  <section class="dictation-stats" :aria-label="t('dictation-stats.title')">
    <header class="dictation-stats__head">
      <h2>{{ t('dictation-stats.title') }}</h2>
      <div class="dictation-stats__tools">
        <button v-if="dueToday > 0" type="button" class="dictation-stats__review" @click="emit('start-review')">
          {{ t('dictation-stats.start-review', { count: dueToday }) }}
        </button>
        <select :value="range" :aria-label="t('dictation-stats.range')" @change="changeRange">
          <option v-for="days in RANGE_OPTIONS" :key="days" :value="days">{{ t(`dictation-stats.range-${days}`) }}</option>
        </select>
      </div>
    </header>

    <p v-if="!stats && loading" class="dictation-stats__state" role="status">{{ t('dictation-stats.loading') }}</p>
    <div v-else-if="failed && !stats" class="dictation-stats__state" role="alert">
      <span>{{ t('dictation-stats.error') }}</span>
      <button type="button" @click="load">{{ t('dictation-stats.retry') }}</button>
    </div>
    <div v-else-if="empty && !loading" class="dictation-stats__state">
      <strong>{{ t('dictation-stats.empty') }}</strong>
      <span>{{ t('dictation-stats.empty-hint') }}</span>
    </div>

    <div v-else class="dictation-stats__body" :class="{ 'is-busy': loading }" :aria-busy="loading">
      <div class="dictation-stats__card dictation-stats__summary">
        <ul class="dictation-stats__kpis">
          <li>
            <span>{{ t('dictation-stats.kpi-today-words') }}</span>
            <strong>{{ formatUiNumber(kpis.todayWords) }}<small>{{ t('dictation-stats.unit-words') }}</small></strong>
          </li>
          <li>
            <span>{{ t('dictation-stats.kpi-today-minutes') }}</span>
            <strong>{{ formatUiNumber(kpis.todayMinutes) }}<small>{{ t('dictation-stats.unit-minutes') }}</small></strong>
          </li>
          <li>
            <span>{{ t('dictation-stats.kpi-total-words') }}</span>
            <strong>{{ formatUiNumber(kpis.totalWords) }}<small>{{ t('dictation-stats.unit-words') }}</small></strong>
          </li>
          <li>
            <span>{{ t('dictation-stats.kpi-total-minutes') }}</span>
            <strong>{{ formatUiNumber(kpis.totalMinutes) }}<small>{{ t('dictation-stats.unit-minutes') }}</small></strong>
          </li>
        </ul>
        <div class="dictation-stats__sub">
          <span>{{ kpis.todayAnswers ? t('dictation-stats.today-accuracy', { percent: kpis.todayAccuracy }) : t('dictation-stats.today-accuracy-none') }}</span>
          <button type="button" class="dictation-stats__link" @click="emit('open-mistakes')">
            {{ t('dictation-stats.open-mistakes', { count: kpis.openMistakes }) }}
          </button>
          <span>{{ t('dictation-stats.known', { count: kpis.known }) }}</span>
        </div>
      </div>

      <article class="dictation-stats__card">
        <h3>{{ t('dictation-stats.chart-learning') }}</h3>
        <DictationStatsBarChart :title="t('dictation-stats.chart-learning')" :bars="learningBars" :stacks="learningStacks" :tooltip="learningTip" />
      </article>
      <article class="dictation-stats__card">
        <h3>{{ t('dictation-stats.chart-minutes') }}</h3>
        <DictationStatsBarChart :title="t('dictation-stats.chart-minutes')" :bars="minuteBars" :stacks="minuteStacks" :tooltip="minutesTip" />
      </article>
      <article class="dictation-stats__card dictation-stats__mode-card">
        <h3>{{ t('dictation-stats.chart-modes') }}</h3>
        <ul class="dictation-stats__modes">
          <li v-for="row in modes" :key="row.mode">
            <span class="dictation-stats__mode-name">{{ t(`dictation-stats.mode-${row.mode}`) }}</span>
            <span class="dictation-stats__track" role="img"
              :aria-label="`${t(`dictation-stats.mode-${row.mode}`)} ${t('dictation-stats.mode-row', { answers: row.answers, percent: row.accuracy })}`">
              <i :style="{ width: `${row.accuracy}%` }" />
            </span>
            <span class="dictation-stats__mode-val">{{ row.answers ? t('dictation-stats.mode-row', { answers: row.answers, percent: row.accuracy }) : t('dictation-stats.mode-none') }}</span>
          </li>
        </ul>
      </article>
    </div>
  </section>
</template>

<style scoped>
.dictation-stats {
  position: relative;
  container-type: inline-size;
  display: grid;
  gap: var(--anth-space-3);
  width: min(100%, 68rem);
  margin-inline: auto;
}
.dictation-stats__head { display: flex; align-items: center; justify-content: flex-end; gap: var(--anth-space-3); }
.dictation-stats__head h2 { position: absolute; width: 1px; height: 1px; margin: -1px; padding: 0; overflow: hidden; clip: rect(0, 0, 0, 0); white-space: nowrap; border: 0; }
.dictation-stats__tools { display: flex; align-items: center; gap: var(--anth-space-2); }
.dictation-stats__review {
  padding: var(--anth-space-1) var(--anth-space-3); border: 0; border-radius: var(--anth-radius-chip);
  background: var(--anth-accent); color: var(--anth-accent-contrast); cursor: pointer;
}
.dictation-stats select {
  padding: var(--anth-space-1) var(--anth-space-2); border: 1px solid var(--anth-rule-strong);
  border-radius: var(--anth-radius-chip); background: var(--anth-surface-raised); color: var(--anth-ink);
}
.dictation-stats__body {
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  gap: var(--anth-space-3);
  transition: opacity 0.15s;
}
.dictation-stats__body.is-busy { opacity: 0.55; }
.dictation-stats__state {
  display: grid; justify-items: center; gap: var(--anth-space-2); padding: var(--anth-space-5);
  color: var(--anth-ink-muted); border: 1px dashed var(--anth-rule-strong); border-radius: var(--anth-radius-card);
}
.dictation-stats__state strong { color: var(--anth-ink); font-family: var(--anth-font-serif); }
.dictation-stats__state button { cursor: pointer; }
.dictation-stats__summary, .dictation-stats__mode-card { grid-column: 1 / -1; }
.dictation-stats__kpis {
  display: grid;
  grid-template-columns: repeat(4, minmax(0, 1fr));
  gap: var(--anth-space-2);
  margin: 0;
  padding: 0;
  list-style: none;
}
.dictation-stats__kpis li {
  display: grid;
  gap: var(--anth-space-1);
  padding-inline: var(--anth-space-2);
}
.dictation-stats__kpis li + li { border-inline-start: 1px solid var(--anth-rule); }
.dictation-stats__kpis span { color: var(--anth-ink-muted); font-size: 13px; }
.dictation-stats__kpis strong { font-family: var(--anth-font-serif); font-size: var(--anth-text-lg); color: var(--anth-ink); }
.dictation-stats__kpis small { margin-left: 2px; font-size: 12px; color: var(--anth-ink-muted); font-weight: normal; }
.dictation-stats__sub {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: var(--anth-space-1) var(--anth-space-4);
  margin-top: var(--anth-space-3);
  padding: var(--anth-space-1) var(--anth-space-2) 0;
  border-top: 1px solid var(--anth-rule);
  color: var(--anth-ink-muted);
  font-size: 13px;
}
.dictation-stats__link { min-height: 28px; padding: 0; border: 0; background: none; color: var(--anth-accent); cursor: pointer; text-decoration: underline; text-underline-offset: 3px; }
.dictation-stats__card { padding: var(--anth-space-3); border: 1px solid var(--anth-rule); border-radius: var(--anth-radius-card); background: var(--anth-surface-raised); }
.dictation-stats__card h3 { margin: 0 0 var(--anth-space-2); font-family: var(--anth-font-serif); font-size: var(--anth-text-small-size); color: var(--anth-ink); }
.dictation-stats__modes { display: grid; gap: var(--anth-space-2); margin: 0; padding: 0; list-style: none; }
.dictation-stats__modes li { display: grid; grid-template-columns: 8em minmax(0, 1fr) 8.5em; align-items: center; gap: var(--anth-space-2); font-size: 13px; color: var(--anth-ink); }
.dictation-stats__track { height: 10px; border-radius: 5px; background: var(--anth-rule); overflow: hidden; }
.dictation-stats__track i { display: block; height: 100%; background: var(--anth-success); border-radius: 5px; }
.dictation-stats__mode-val { text-align: right; color: var(--anth-ink-muted); }
@container (max-width: 700px) {
  .dictation-stats__body { grid-template-columns: minmax(0, 1fr); }
}
@container (max-width: 420px) {
  .dictation-stats__kpis { grid-template-columns: repeat(2, minmax(0, 1fr)); }
  .dictation-stats__kpis li:nth-child(odd) { border-inline-start: 0; }
  .dictation-stats__modes li { grid-template-columns: 5.5em minmax(0, 1fr) 7em; }
}
</style>
