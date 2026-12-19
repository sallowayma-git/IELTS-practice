import { computed, onBeforeUnmount, onMounted, ref, shallowRef, watch } from 'vue'
import { listHistory, listHistoryActivityDays } from '@/api/history-repository.js'
import { usePracticeClock } from '@/composables/usePracticeClock.js'
import { useDeviceSyncRefresh } from '@/composables/useDeviceSyncRefresh.js'
import { createRequestGate } from '@/utils/request-gate.js'
import { t } from '@/i18n/index.js'
import { ACTIVITIES, toRecord } from '@/modules/history/records.js'
import { buildDashboard } from './dashboardCore.js'

/** Overview data: one aggregate over every day plus a short recent slice per activity. */
const RECENT_PER_ACTIVITY = 40

export function useDashboard() {
  const items = shallowRef([])
  const records = computed(() => items.value.map(toRecord))
  const days = shallowRef([])
  const loaded = ref(false)
  const loading = ref(false)
  const failed = ref(false)
  const error = computed(() => failed.value ? t('dashboard.load-failed') : '')
  const { now, today, resumed } = usePracticeClock()
  const requests = createRequestGate()
  let requestedDay
  const dashboard = computed(() => buildDashboard(records.value, days.value, now.value))

  async function load() {
    if (loading.value && requestedDay === today.value) return
    const request = requests.begin()
    requestedDay = today.value
    loading.value = true
    failed.value = false
    try {
      // Streak and the last seven days share one complete activity aggregate.
      const [activityDays, ...pages] = await Promise.all([
        listHistoryActivityDays(),
        ...Object.keys(ACTIVITIES).map((activity) => listHistory({ activity, limit: RECENT_PER_ACTIVITY }))
      ])
      if (!requests.isCurrent(request)) return
      days.value = activityDays
      items.value = pages.flatMap((page) => page.items || [])
      loaded.value = true
    } catch (loadError) {
      if (!requests.isCurrent(request)) return
      console.error('Dashboard history unavailable', loadError)
      failed.value = true
    } finally {
      if (requests.isCurrent(request)) loading.value = false
    }
  }

  onMounted(load)
  watch([today, resumed], load)
  useDeviceSyncRefresh(load, { busy: () => loading.value })
  onBeforeUnmount(requests.invalidate)
  return { dashboard, loaded, loading, error, load }
}
