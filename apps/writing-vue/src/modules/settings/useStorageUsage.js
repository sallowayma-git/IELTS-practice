import { computed, reactive, ref } from 'vue'
import { getStorageUsage } from '@/api/settings-repository.js'
import { storageChart } from './storageUsage.js'

// One read feeds tab counts, storage breakdown and history controls.
// A late pre-cleanup response cannot replace the post-cleanup measurements.
export function useStorageUsage() {
  const usage = ref(null)
  const busy = ref(false)
  const error = ref(false)
  const chart = computed(() => usage.value && storageChart(usage.value))
  let request = 0
  async function refresh() {
    const id = ++request
    busy.value = true
    error.value = false
    try {
      const result = await getStorageUsage()
      if (request !== id) return
      usage.value = result
      error.value = !result
    } catch {
      if (request !== id) return
      usage.value = null
      error.value = true
    } finally {
      if (request === id) busy.value = false
    }
  }
  return reactive({ usage, chart, busy, error, refresh })
}
