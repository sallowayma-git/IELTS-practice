<template>
  <template v-if="kind === 'practice-rhythm'">
    <p class="review-caption"><strong>{{ rhythm.active }} {{ t('history.7-days') }}</strong>{{ t('history.with-practice') }} {{ rhythm.count }} {{ t('history.sessions') }} {{ rhythm.minutes }} {{ t('reading.minutes') }}</p>
    <ol class="rhythm-days" :aria-label="t('history.practice-sessions-over-the-past-seven')">
      <li v-for="day in rhythm.days" :key="day.label" :class="{ 'is-active': day.count }">
        <span>{{ day.label }}</span><strong>{{ day.count }}</strong>
      </li>
    </ol>
  </template>
  <template v-else-if="kind === 'recent-performance'">
    <p class="review-caption">{{ t('history.average-scores-for-the-last-5') }}</p>
    <ul v-if="performance.length" class="review-rows">
      <li v-for="row in performance" :key="row.key">
        <span>{{ row.label }}</span>
        <strong>{{ row.average }}</strong>
        <span v-if="row.change" :class="row.direction">{{ row.change }}</span>
        <span v-else class="review-caption">{{ row.count < 5 ? t('history.only-attempts', { p0: (row.count) }) : t('history.attempts-no-comparison-yet', { p0: (row.count) }) }}</span>
      </li>
    </ul>
    <p v-else class="review-caption">{{ t('history.no-graded-practice-in-this-range') }}</p>
  </template>
  <template v-else>
    <p class="review-caption">{{ t('history.review-the-lowest-scoring-attempt-among') }}</p>
    <ul v-if="reviews.length" class="review-rows">
      <li v-for="row in reviews" :key="row.id">
        <RouterLink :to="row.detailRoute" class="review-link">
          <span>{{ activityLabel(row.activity) }}</span>
          <strong>{{ row.title }}</strong>
          <span>{{ formatScore(row.activity, row.score.value) }}</span>
        </RouterLink>
      </li>
    </ul>
    <p v-else class="review-caption">{{ t('history.no-graded-practice-in-this-range-2') }}</p>
  </template>
</template>

<script setup>
import { t } from '../../../i18n/index.js'
import { computed } from 'vue'
import { ACTIVITIES, activityLabel, sortNewestFirst } from '../records.js'

const props = defineProps({
  kind: { type: String, required: true },
  records: { type: Array, required: true }
})

const completed = computed(() => props.records.filter(record => record.status === 'completed'))
const rhythm = computed(() => {
  const today = new Date()
  const days = Array.from({ length: 7 }, (_, index) => {
    const date = new Date(today.getFullYear(), today.getMonth(), today.getDate() - 6 + index)
    return { label: `${date.getMonth() + 1}/${date.getDate()}`, count: 0, seconds: 0 }
  })
  const byDay = new Map(days.map(day => [day.label, day]))
  const start = new Date(today.getFullYear(), today.getMonth(), today.getDate() - 6)
  const end = new Date(today.getFullYear(), today.getMonth(), today.getDate() + 1)
  for (const record of completed.value) {
    const date = new Date(record.occurredAt)
    if (!(date >= start && date < end)) continue
    const day = byDay.get(`${date.getMonth() + 1}/${date.getDate()}`)
    day.count += 1
    day.seconds += record.durationSec
  }
  return {
    days,
    active: days.filter(day => day.count > 0).length,
    count: days.reduce((count, day) => count + day.count, 0),
    minutes: Math.round(days.reduce((total, day) => total + day.seconds, 0) / 60)
  }
})

const scoredBySubject = computed(() => {
  const groups = new Map()
  for (const record of sortNewestFirst(completed.value)) {
    if (!ACTIVITIES[record.activity] || !Number.isFinite(record.score.value)) continue
    if (!groups.has(record.activity)) groups.set(record.activity, [])
    const group = groups.get(record.activity)
    if (group.length < 10) group.push(record)
  }
  return groups
})

function formatScore(activity, value) {
  const score = ACTIVITIES[activity].summary.format(value)
  return activity === 'writing' ? score + ' Band' : score
}

function mean(rows) {
  return rows.reduce((sum, row) => sum + row.score.value, 0) / rows.length
}

const performance = computed(() => [...scoredBySubject.value].map(([key, entries]) => {
  const recent = entries.slice(0, 5)
  const average = formatScore(key, mean(recent))
  const row = { key, label: activityLabel(key), count: entries.length, average }
  if (entries.length < 10) return row

  const diff = mean(recent) - mean(entries.slice(5))
  const delta = Math.round((key === 'writing' ? 10 : 100) * Math.abs(diff))
  const magnitude = key === 'writing' ? `${(delta / 10).toFixed(1)} Band` : t('history.percentage-points', { p0: (delta) })
  return {
    ...row,
    direction: delta ? (diff > 0 ? 'is-up' : 'is-down') : '',
    change: delta ? `${diff > 0 ? '+' : '−'}${magnitude}` : t('history.no-change')
  }
}))

const reviews = computed(() => [...scoredBySubject.value.values()].flatMap(entries => {
  const candidates = entries.slice(0, 5).filter(entry => entry.detailRoute)
  return candidates.sort((a, b) => a.score.value - b.score.value).slice(0, 1)
}))
</script>

<style scoped>
.review-caption { margin: var(--anth-space-2) 0; color: var(--anth-ink-muted); font-size: var(--anth-text-small-size); }
.review-caption strong { margin-inline-end: .35rem; color: var(--anth-ink); }
.rhythm-days { display: grid; grid-template-columns: repeat(7, minmax(0, 1fr)); gap: .25rem; list-style: none; padding: 0; margin: var(--anth-space-3) 0 0; }
.rhythm-days li { display: grid; place-items: center; gap: .2rem; padding: .35rem 0; border-radius: 8px; background: var(--anth-canvas); color: var(--anth-ink-muted); font-size: var(--anth-text-small-size); }
.rhythm-days li.is-active { background: var(--anth-accent-soft); color: var(--anth-ink); }
.review-rows { display: grid; grid-template-columns: minmax(0, 1fr); list-style: none; margin: 0; padding: 0; }
.review-rows li { min-width: 0; display: flex; align-items: center; justify-content: space-between; gap: .5rem; padding-block: .5rem; border-bottom: 1px solid var(--anth-rule); }
.review-rows li:last-child { border-bottom: 0; }
.review-link { display: flex; align-items: center; gap: .5rem; width: 100%; min-width: 0; color: var(--anth-ink); }
.review-link strong { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.review-link span { flex: none; font-size: var(--anth-text-small-size); }
.is-up { color: var(--anth-success); }
.is-down { color: var(--anth-danger); }
</style>
