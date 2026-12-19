import { framelessRouteNames } from '../config/frameless-routes.js'
import { historyPosition } from '../modules/history/return.js'

let cancelRestore = null

export function routeScrollBehavior(to, from, savedPosition) {
  cancelRestore?.()
  if (to.hash || to.path === from.path) return false
  if (to.name === 'History' && historyPosition(to.fullPath)) return false
  if (!savedPosition) return { top: 0, left: 0, behavior: 'instant' }

  // Exam views own their viewport. Reading browse can restore a specific
  // asset after hydrating the learner's saved filters and position.
  if (framelessRouteNames.has(to.name)) return false
  if (to.name === 'PracticeLibrary' && to.query?.view === 'browse') return false
  return restoreDocumentPosition(savedPosition)
}

function restoreDocumentPosition(position) {
  const root = document.scrollingElement
  const fits = () => root.scrollHeight - root.clientHeight >= position.top
  if (!root || fits() || typeof ResizeObserver === 'undefined') return position

  // Vue Router has rendered the page, but a list may still be awaiting data.
  // Stop following layout as soon as the user takes over or navigates again.
  return new Promise((resolve) => {
    const controller = new AbortController()
    const observer = new ResizeObserver(() => {
      if (controller.signal.aborted) return
      if (fits()) return finish(position)
      // Reach the sentinel on long, incrementally populated lists.
      window.scrollTo({ ...position, behavior: 'instant' })
    })
    // The list might have shrunk since this history entry was created.
    const limit = setTimeout(() => finish(position), 5000)

    function finish(result) {
      observer.disconnect()
      controller.abort()
      clearTimeout(limit)
      cancelRestore = null
      resolve(result)
    }

    cancelRestore = () => finish(false)
    for (const event of ['wheel', 'touchstart', 'pointerdown', 'keydown']) {
      window.addEventListener(event, cancelRestore, { capture: true, passive: true, signal: controller.signal })
    }
    observer.observe(document.body)
  })
}
