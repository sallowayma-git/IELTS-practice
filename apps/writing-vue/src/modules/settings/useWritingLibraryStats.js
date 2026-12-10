import { t, formatUiDate, formatUiNumber } from '@/i18n/index.js'
import { computed, ref } from 'vue'
import { topics } from '@/api/client.js'

const PENDING = 'pending'
const OFFLINE = 'offline'

// Shared by the 题库与练习记录 row and the library dialog.
const stats = ref({ total: PENDING, task1: PENDING, task2: PENDING, lastUpdate: PENDING })

const status = computed(() => {
  if (stats.value.total === OFFLINE) return t('settings.writing-topic-statistics-are-waiting-to-sync')
  if (stats.value.total === PENDING) return t('settings.syncing-writing-topic-statistics')
  return t('settings.writing-bank-index-loaded')
})

const summary = computed(() => {
  const { total, task1, task2 } = stats.value
  if (typeof total !== 'number') return status.value
  return t('settings.writing-question-bank-questions-task-1-task', { p0: formatUiNumber(total), p1: formatUiNumber(task1), p2: formatUiNumber(task2) })
})

function normalize(payload) {
  const rows = Array.isArray(payload?.byType) ? payload.byType : []
  const byType = rows.reduce((acc, row) => {
    const key = String(row?.type || '').trim().toLowerCase()
    const count = Number(row?.count)
    if (key && Number.isFinite(count)) acc[key] = count
    return acc
  }, {})
  const count = (value) => (Number.isFinite(Number(value)) ? Number(value) : 0)
  return {
    total: count(payload?.total),
    task1: count(byType.task1),
    task2: count(byType.task2),
    lastUpdate: new Date().toISOString()
  }
}

async function load() {
  try {
    stats.value = normalize(await topics.getStatistics())
  } catch (error) {
    console.error(t('settings.could-not-load-writing-topic-statistics'), error)
    stats.value = { total: OFFLINE, task1: OFFLINE, task2: OFFLINE, lastUpdate: OFFLINE }
  }
}

const displayStats = computed(() => {
  const { total, task1, task2, lastUpdate } = stats.value
  const count = value => typeof value === 'number' ? formatUiNumber(value)
    : t(value === PENDING ? 'settings.loading' : 'settings.not-connected')
  return {
    total: count(total),
    task1: count(task1),
    task2: count(task2),
    lastUpdate: lastUpdate === PENDING ? t('settings.loading')
      : lastUpdate === OFFLINE ? t('settings.waiting-for-the-local-service')
        : formatUiDate(lastUpdate, { dateStyle: 'medium', timeStyle: 'short' })
  }
})

export function useWritingLibraryStats() {
  return { stats: displayStats, status, summary, load }
}
