import { onScopeDispose, readonly, ref } from 'vue'

// Tablets, projectors and small windows: too narrow or too short for the full
// page chrome. CSS that belongs to the same layout repeats this exact query.
export const COMPACT_QUERY = '(max-width: 1100px), (max-height: 800px)'

export function useCompactLayout() {
  const query = window.matchMedia(COMPACT_QUERY)
  const compact = ref(query.matches)
  const update = (event) => { compact.value = event.matches }
  query.addEventListener('change', update)
  onScopeDispose(() => query.removeEventListener('change', update))
  return readonly(compact)
}
