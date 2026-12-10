import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from 'vue'

// The element that actually scrolls the sentinel: nearest overflow-y auto/scroll
// ancestor, or null (viewport) when the page itself scrolls. An implicit root
// clips to the visible box, so rootMargin would never pre-load; resolve it.
function scrollParent(el) {
  for (let node = el?.parentElement; node && node !== document.body; node = node.parentElement) {
    const { overflowY } = getComputedStyle(node)
    if (overflowY === 'auto' || overflowY === 'scroll') return node
  }
  return null
}

// Calls onReach() whenever `sentinel` is within rootMargin of its scroll root.
// IntersectionObserver only reports changes, so after appending items call
// recheck(): it re-observes and fires again if the sentinel is still near.
export function useInfiniteScroll(sentinel, onReach, { rootMargin = '600px 0px' } = {}) {
  let observer = null
  let frame = 0

  function disconnect() {
    observer?.disconnect()
    observer = null
  }

  function connect() {
    disconnect()
    const el = sentinel.value
    if (!el || typeof IntersectionObserver === 'undefined') return
    observer = new IntersectionObserver((entries) => {
      if (entries.some((entry) => entry.isIntersecting)) onReach()
    }, { root: scrollParent(el), rootMargin })
    observer.observe(el)
  }

  // Layout breakpoints move the scroll root between a container and the viewport.
  function onResize() {
    cancelAnimationFrame(frame)
    frame = requestAnimationFrame(connect)
  }

  watch(sentinel, connect, { flush: 'post' })
  onMounted(() => {
    connect()
    window.addEventListener('resize', onResize)
  })
  onBeforeUnmount(() => {
    window.removeEventListener('resize', onResize)
    cancelAnimationFrame(frame)
    disconnect()
  })

  return { recheck: connect }
}

// Incremental rendering of an in-memory list: show `batch` items, grow by `batch`
// whenever the sentinel nears the viewport. Collapses back to one batch when
// `resetOn()` changes (filters/search/sort), not when the data merely refreshes,
// so toggling a flag on a card never loses the scroll depth.
//   showAll(): true renders everything (search results, pick-to-select flows).
//   revealWhere(pred): grow just enough to render the first item matching pred.
export function useIncrementalList(items, { batch = 60, resetOn = () => null, showAll = () => false } = {}) {
  const count = ref(batch)
  const sentinel = ref(null)
  const visibleItems = computed(() => (showAll() ? items.value : items.value.slice(0, count.value)))
  const hasMore = computed(() => !showAll() && count.value < items.value.length)

  const { recheck } = useInfiniteScroll(sentinel, () => {
    if (!hasMore.value) return
    count.value += batch
    nextTick(recheck)
  })

  watch(resetOn, () => { count.value = batch })

  function revealWhere(predicate) {
    const index = items.value.findIndex(predicate)
    if (index >= count.value) count.value = index + batch
  }

  return { visibleItems, hasMore, sentinel, revealWhere }
}
