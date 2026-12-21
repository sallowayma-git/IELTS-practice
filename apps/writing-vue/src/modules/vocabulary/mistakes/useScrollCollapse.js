import { onBeforeUnmount, onMounted, ref } from 'vue'

/**
 * True while the page scrolls down; false when scrolling up. Only the document
 * or a scroller that contains `rootRef` counts, so dropdown lists are ignored.
 */
export function useScrollCollapse(rootRef, threshold = 8) {
  const collapsed = ref(false)
  const lastTop = new WeakMap()

  function pageScroller(target) {
    if (target === document) return document.scrollingElement
    return target.contains?.(rootRef.value) ? target : null
  }

  function onScroll(event) {
    const el = pageScroller(event.target)
    if (!el || typeof el.scrollTop !== 'number') return
    const previous = lastTop.get(el) ?? el.scrollTop
    if (Math.abs(el.scrollTop - previous) < threshold) return
    collapsed.value = el.scrollTop > previous
    lastTop.set(el, el.scrollTop)
  }

  onMounted(() => document.addEventListener('scroll', onScroll, true))
  onBeforeUnmount(() => document.removeEventListener('scroll', onScroll, true))
  return collapsed
}
