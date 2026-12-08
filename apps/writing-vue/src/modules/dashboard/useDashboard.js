import { computed, onMounted, ref } from 'vue'
import { listHistory, listHistoryActivityDays } from '@/api/history-repository.js'
import { ACTIVITIES, toRecord } from '@/modules/history/records.js'
import { buildDashboard } from './dashboardCore.js'

/** Overview data: one aggregate over every day plus a short recent slice per activity. */
const RECENT_PER_ACTIVITY = 40

export function useDashboard() {
  const records = ref([])
  const days = ref([])
  const loaded = ref(false)
  const loading = ref(false)
  const error = ref('')
  const now = ref(new Date())
  const dashboard = computed(() => buildDashboard(records.value, days.value, now.value))

  async function load() {
    loading.value = true
    error.value = ''
    try {
      // Streak and this week span the whole history, so they come from the
      // per-day aggregate; scores, trends and the recent list only need the
      // newest few records of each activity.
      const [activityDays, ...pages] = await Promise.all([
        listHistoryActivityDays(),
        ...Object.keys(ACTIVITIES).map((activity) => listHistory({ activity, limit: RECENT_PER_ACTIVITY }))
      ])
      days.value = activityDays
      records.value = pages.flatMap((page) => page.items || []).map(toRecord)
      loaded.value = true
    } catch (loadError) {
      // Technical detail goes to the console; the learner sees a fixed sentence.
      console.error('读取练习记录失败:', loadError)
      records.value = []
      days.value = []
      error.value = '练习记录读取失败'
    } finally {
      now.value = new Date()
      loading.value = false
    }
  }

  onMounted(load)
  return { dashboard, loaded, loading, error, load }
}
