import { computed, onBeforeUnmount, ref, watch } from 'vue'
import { formatUiError } from '@/i18n/index.js'
import { deleteThread, listThreads, pinThread, renameThread } from '@/api/companion-client.js'
import { groupThreads } from '../groups.js'

const SEARCH_DEBOUNCE_MS = 250
const PAGE_SIZE = 40

/** Sidebar state: filter, debounced search, paging and per-thread mutations. */
export function useCompanionThreads() {
  const items = ref([])
  const filter = ref('all')
  const query = ref('')
  const nextCursor = ref(null)
  const loading = ref(false)
  const error = ref('')
  let ticket = 0
  let timer = 0

  const searching = computed(() => query.value.trim().length > 0)
  const groups = computed(() => groupThreads(items.value))

  async function fetchPage(cursor) {
    const request = { filter: filter.value, limit: PAGE_SIZE }
    if (searching.value) request.query = query.value.trim()
    if (cursor) request.cursor = cursor
    return listThreads(request)
  }

  async function refresh() {
    const mine = ++ticket
    loading.value = true
    try {
      const page = await fetchPage(null)
      if (mine !== ticket) return
      items.value = page.items
      nextCursor.value = page.nextCursor ?? null
      error.value = ''
    } catch (failure) {
      if (mine === ticket) error.value = formatUiError(failure, 'companion.threads-failed')
    } finally {
      if (mine === ticket) loading.value = false
    }
  }

  async function loadMore() {
    if (!nextCursor.value || loading.value) return
    const mine = ticket
    loading.value = true
    try {
      const page = await fetchPage(nextCursor.value)
      if (mine !== ticket) return
      items.value = [...items.value, ...page.items]
      nextCursor.value = page.nextCursor ?? null
    } catch (failure) {
      error.value = formatUiError(failure, 'companion.threads-failed')
    } finally {
      loading.value = false
    }
  }

  /** Put a fresh summary (from a stream event or a mutation) at its place without a round trip. */
  function upsert(thread) {
    const rest = items.value.filter((item) => item.id !== thread.id)
    const matches = filter.value === 'all' || filter.value === thread.kind
    if (!matches || searching.value) return
    items.value = [thread, ...rest].sort((a, b) => String(b.lastMessageAt).localeCompare(String(a.lastMessageAt)))
  }

  const patch = (thread) => {
    items.value = items.value.map((item) => (item.id === thread.id ? { ...item, ...thread, matchSnippet: item.matchSnippet } : item))
  }

  const rename = async (id, title) => patch(await renameThread(id, title))
  const pin = async (id, pinned) => patch(await pinThread(id, pinned))
  async function remove(id) {
    await deleteThread(id)
    items.value = items.value.filter((item) => item.id !== id)
  }

  watch(filter, refresh)
  watch(query, () => {
    clearTimeout(timer)
    timer = setTimeout(refresh, SEARCH_DEBOUNCE_MS)
  })
  onBeforeUnmount(() => clearTimeout(timer))

  return { items, groups, filter, query, searching, nextCursor, loading, error, refresh, loadMore, upsert, patch, rename, pin, remove }
}
