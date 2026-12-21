import { computed, ref, shallowRef } from 'vue'
import { saveStudy } from '@/api/expressions.js'

// One write at a time; a failed write stays visible until retried or skipped,
// and blocks leaving the page so progress is never dropped silently.
export function useParaphraseSaves() {
  const busy = ref(false)
  const failedChange = shallowRef(null)
  const pending = computed(() => busy.value || !!failedChange.value)

  async function save(change) {
    busy.value = true
    try {
      await saveStudy(change)
      failedChange.value = null
    } catch {
      failedChange.value = change
    } finally {
      busy.value = false
    }
  }

  return { busy, failedChange, pending, save }
}
