const DETAIL_ROUTES = new Set([
  'Result', 'PracticeReadingReview', 'PracticeListeningReview',
  'PracticeReadingSuiteReview', 'PracticeReadingSuite', 'OnlineReadingSuite',
  'PracticeReading'
])

const isHistoryPath = path => typeof path === 'string' && (path === '/history' || path.startsWith('/history?'))

// Keep the source on the browser entry so a reload, suite part change or
// visit to another review in the same chain can still exit to the list.
export function installHistoryReturn(router) {
  let current = null
  router.afterEach((to, from, failure) => {
    if (failure) return
    const state = window.history.state || {}
    const { position } = state
    if (current && DETAIL_ROUTES.has(to.name) && position === current.position + 1 && state.back === from.fullPath) {
      const origin = from.name === 'History'
        ? { path: from.fullPath, position: current.position }
        : current.origin
      if (origin && !state.practiceHistoryOrigin) {
        window.history.replaceState({ ...state, practiceHistoryOrigin: origin }, '')
      }
    }
    current = { position, origin: DETAIL_ROUTES.has(to.name) ? window.history.state?.practiceHistoryOrigin : null }
  })
}

export function historyReturnPath(route) {
  if (!route || !DETAIL_ROUTES.has(route.name) || typeof window === 'undefined') return null
  void route.fullPath
  const state = window.history.state
  const path = state?.practiceHistoryOrigin?.path
  if (isHistoryPath(path)) return path
  return !state?.replaced && isHistoryPath(state?.back) ? state.back : null
}

export function returnToHistory(router, route, event) {
  const path = historyReturnPath(route)
  if (!path || (event && (event.button !== 0 || event.metaKey || event.altKey || event.ctrlKey || event.shiftKey))) return false
  event?.preventDefault()
  const state = window.history.state
  const steps = state.position - state.practiceHistoryOrigin?.position
  if (Number.isInteger(steps) && steps > 0) router.go(-steps)
  else if (state.back === path) router.back()
  else router.replace(path)
  return true
}

// Save both scroll containers because the history page can use the document
// scroll on narrow layouts and its own scroll region on desktop.
export function rememberHistoryPosition(path, page, onlineOpen) {
  const state = window.history.state
  if (state?.current !== path || !page) return
  window.history.replaceState({
    ...state,
    practiceHistoryPosition: { page: page.scrollTop, document: window.scrollY, onlineOpen }
  }, '')
}

export function historyPosition(path) {
  const state = window.history.state
  return state?.current === path ? state.practiceHistoryPosition : null
}
