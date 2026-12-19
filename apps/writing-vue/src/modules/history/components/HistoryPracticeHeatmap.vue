<template>
  <section class="practice-heatmap" :aria-label="t('history.monthly-practice-counts')">
    <header class="practice-heatmap__bar">
      <div class="practice-heatmap__month">
        <button type="button" class="btn btn-ghost btn-sm" :aria-label="t('history.previous-month')" @click="changeMonth(-1)"><DoodleIcon name="left" tone="sky" /></button>
        <strong data-practice-month>{{ monthTitle }}</strong>
        <button type="button" class="btn btn-ghost btn-sm" :aria-label="t('history.next-month')" :disabled="month >= currentMonth" @click="changeMonth(1)"><DoodleIcon name="right" /></button>
      </div>
      <p class="section-meta" role="status">
        {{ loading ? t('history.counting-practice-sessions') : error || (t('history.completed') + " " + total + " " + t('history.practice-sessions')) }}
      </p>
    </header>
    <template v-if="!loading && !error">
      <div class="practice-heatmap__grid" aria-hidden="true">
        <span v-for="weekday in weekdays" :key="weekday">{{ weekday }}</span>
      </div>
      <ol class="practice-heatmap__grid practice-heatmap__days" :aria-label="monthTitle">
        <li v-for="day in dayCount" :key="day" :style="day === 1 ? { gridColumn: firstColumn } : null"
          :data-heat="heat(counts.get(day) || 0)" :data-practice-count="counts.get(day) || 0"
          :title="dayLabel(day)">
          <button type="button" data-practice-day @click="calendar.open('day', isoOf(day))">
            <span aria-hidden="true">{{ day }}</span>
            <small v-if="counts.has(day)" aria-hidden="true">{{ counts.get(day) }}</small>
            <span class="sr-only">{{ dayLabel(day) }}</span>
          </button>
        </li>
      </ol>
      <ul class="practice-heatmap__legend" :aria-label="t('history.daily-practice-count-legend')">
        <li v-for="(label, level) in legend" :key="label"><span :data-heat="level" aria-hidden="true" />{{ label }}</li>
      </ul>
    </template>
  </section>
</template>

<script setup>
import { t, formatUiDate } from '../../../i18n/index.js'
import DoodleIcon from '@/components/DoodleIcon.vue'
import { computed, ref, watch } from 'vue'
import { useCalendarRoute } from '@/modules/calendar/useCalendar.js'
import { usePracticeClock } from '@/composables/usePracticeClock.js'
import { listHistoryActivityDays } from '@/api/history-repository.js'
import { activityDayCounts, dailyPracticeCounts, practiceDayRange, practiceMonth } from '../practiceCalendar.js'

const props = defineProps({
  revision: { type: Number, default: 0 },
  onlineSuites: { type: Array, default: () => [] }
})
const calendar = useCalendarRoute()
const { today } = usePracticeClock()
const thisMonth = computed(() => today.value.slice(0, 7))
const currentMonth = computed(() => new Date(`${thisMonth.value}-01T00:00:00`))
const selectedMonth = ref(null)
const month = computed(() => selectedMonth.value || currentMonth.value)
const range = computed(() => practiceMonth(month.value))
const dayCount = computed(() => new Date(range.value.end.getFullYear(), range.value.end.getMonth(), 0).getDate())
const firstColumn = computed(() => ((range.value.start.getDay() + 6) % 7) + 1)
const monthTitle = computed(() => formatUiDate(month.value, { month: 'long', year: 'numeric' }))
const activityDays = ref([])
const counts = computed(() => {
  const merged = activityDayCounts(activityDays.value)
  const online = dailyPracticeCounts(
    props.onlineSuites.map(suite => ({ status: suite.status, submittedAt: suite.completedAt })),
    range.value
  )
  for (const [day, count] of online) merged.set(day, (merged.get(day) || 0) + count)
  return merged
})
const total = computed(() => [...counts.value.values()].reduce((sum, count) => sum + count, 0))
const loading = ref(false)
const error = ref('')
const weekdays = computed(() => [t('history.mon'), t('history.tue'), t('history.wed'), t('history.thu'), t('history.fri'), t('history.sat'), t('history.sun')])
const legend = computed(() => [t('history.none'), t('history.1-session'), t('history.2-3-sessions'), t('history.4-6-sessions'), t('history.7-sessions')])

function heat(count) {
  return [1, 2, 4, 7].filter(minimum => count >= minimum).length
}

function dayLabel(day) {
  const date = new Date(month.value.getFullYear(), month.value.getMonth(), day)
  return t('history.practice-date', { date: formatUiDate(date, { dateStyle: 'long' }), count: counts.value.get(day) || 0 })
}

function isoOf(day) {
  const pad = (value) => String(value).padStart(2, '0')
  return `${month.value.getFullYear()}-${pad(month.value.getMonth() + 1)}-${pad(day)}`
}

function changeMonth(delta) {
  const next = new Date(month.value.getFullYear(), month.value.getMonth() + delta, 1)
  selectedMonth.value = next < currentMonth.value ? next : null
}

watch([range, () => props.revision], async ([monthRange], _, onCleanup) => {
  let current = true
  onCleanup(() => { current = false })
  loading.value = true
  error.value = ''
  try {
    const rows = await listHistoryActivityDays(practiceDayRange(monthRange))
    if (current) activityDays.value = rows
  } catch {
    if (current) error.value = t('history.practice-counts-are-temporarily-unavailable')
  } finally {
    if (current) loading.value = false
  }
}, { immediate: true })
</script>

<style scoped>
.practice-heatmap { display: grid; gap: var(--anth-space-2); }
.practice-heatmap__bar, .practice-heatmap__month, .practice-heatmap__legend {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: var(--anth-space-2);
}
.practice-heatmap__bar { justify-content: space-between; }
.practice-heatmap__bar p { margin: 0; }
.practice-heatmap__grid { display: grid; grid-template-columns: repeat(7, minmax(0, 1fr)); gap: 4px; text-align: center; }
.practice-heatmap__days, .practice-heatmap__legend { margin: 0; padding: 0; list-style: none; }
.practice-heatmap__days li {
  border: 1px solid var(--anth-rule);
  border-radius: var(--anth-radius-xs);
  font-variant-numeric: tabular-nums;
}
.practice-heatmap__days button {
  display: flex;
  flex-wrap: wrap;
  align-items: baseline;
  justify-content: center;
  gap: 0 4px;
  inline-size: 100%;
  min-height: 30px;
  padding: 3px;
  border: 0;
  border-radius: inherit;
  background: none;
  color: inherit;
  font: inherit;
  cursor: pointer;
}
.practice-heatmap__days button:hover { box-shadow: inset 0 0 0 1.5px var(--anth-accent); }
.practice-heatmap__days button:focus-visible { outline: 2px solid var(--anth-accent); outline-offset: 1px; }
.practice-heatmap__days small { font-size: 0.72em; font-weight: var(--anth-weight-semibold); }
.practice-heatmap__legend { font-size: var(--anth-text-small-size); }
.practice-heatmap__legend li { display: inline-flex; align-items: center; gap: 4px; }
.practice-heatmap__legend span { width: 0.9em; height: 0.9em; border: 1px solid var(--anth-rule); border-radius: 3px; }
[data-heat="0"] { background: var(--anth-surface); }
[data-heat="1"] { background: color-mix(in srgb, var(--anth-accent) 13%, var(--anth-surface-raised)); }
[data-heat="2"] { background: color-mix(in srgb, var(--anth-accent) 25%, var(--anth-surface-raised)); }
[data-heat="3"] { background: color-mix(in srgb, var(--anth-accent) 42%, var(--anth-surface-raised)); }
[data-heat="4"] { background: color-mix(in srgb, var(--anth-accent) 60%, var(--anth-surface-raised)); }
</style>
