import { nextTick, ref } from 'vue'

const THRESHOLD_PX = 48

/**
 * Follow streamed output while the reader sits at the bottom; stop the moment
 * they scroll up and offer a way back.
 */
export function useStickToBottom(scroller) {
  const stuck = ref(true)

  const onScroll = () => {
    const el = scroller.value
    if (el) stuck.value = el.scrollHeight - el.scrollTop - el.clientHeight <= THRESHOLD_PX
  }

  async function scrollToBottom({ smooth = false, force = false } = {}) {
    if (!force && !stuck.value) return
    await nextTick()
    const el = scroller.value
    if (!el) return
    el.scrollTo({ top: el.scrollHeight, behavior: smooth ? 'smooth' : 'instant' })
    stuck.value = true
  }

  /** Keep the viewport on the same line after older messages were prepended. */
  async function keepPositionAround(prepend) {
    const el = scroller.value
    const before = el ? el.scrollHeight - el.scrollTop : 0
    await prepend()
    await nextTick()
    if (el) el.scrollTop = el.scrollHeight - before
  }

  return { stuck, onScroll, scrollToBottom, keepPositionAround }
}
