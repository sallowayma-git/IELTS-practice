import { onBeforeUnmount, onMounted, ref } from 'vue'
import { loadReviewQueue, rateReview } from '@/api/review-repository.js'
import { formatUiError } from '@/i18n/index.js'
import { createRequestGate } from '@/utils/request-gate.js'

/**
 * The review queue, loaded on mount and again whenever the window becomes
 * visible. A refresh keeps showing the old queue; only the first load is a
 * blocking state.
 */
export function useReviewQueue() {
  const queue = ref(null)
  const loading = ref(false)
  const error = ref('')
  const saving = ref(false)
  const gate = createRequestGate()

  async function load() {
    const id = gate.begin()
    loading.value = !queue.value
    error.value = ''
    try {
      const next = await loadReviewQueue()
      if (gate.isCurrent(id)) queue.value = next
    } catch (failure) {
      if (gate.isCurrent(id) && !queue.value) error.value = formatUiError(failure, 'memory.review-load-failed')
    } finally {
      if (gate.isCurrent(id)) loading.value = false
    }
  }

  /** `grade` 0..3, or null to undo today's rating. Throws on failure. */
  async function rate(assetId, grade) {
    saving.value = true
    gate.invalidate()
    try {
      queue.value = await rateReview(assetId, grade)
    } finally {
      saving.value = false
    }
  }

  const refresh = () => { if (!document.hidden) void load() }
  onMounted(() => {
    void load()
    document.addEventListener('visibilitychange', refresh)
  })
  onBeforeUnmount(() => {
    gate.invalidate()
    document.removeEventListener('visibilitychange', refresh)
  })

  return { queue, loading, error, saving, load, rate }
}
