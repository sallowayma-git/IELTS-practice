const DETAIL_ROUTES = new Set([
  'Result', 'PracticeReadingReview', 'PracticeListeningReview',
  'PracticeReadingSuiteReview', 'PracticeReadingSuite', 'OnlineReadingSuite',
  'PracticeReading'
])
// What a paper opened from a set, or from My questions, can pass through on its way back.
const PRACTICE_ROUTES = new Set([
  'PracticeReading', 'PracticeReadingReview', 'PracticeListening', 'PracticeListeningReview',
  'Compose', 'Evaluating', 'Result'
])

const isHistoryPath = path => typeof path === 'string' && (path === '/history' || path.startsWith('/history?'))
export const isSetSessionPath = path => typeof path === 'string' && path.startsWith('/sets/session/')
const isMyQuestionsPath = path => typeof path === 'string' && /^\/my-questions(?:$|[/?])/.test(path)
const returnsFrom = (name, path) => (isHistoryPath(path) && DETAIL_ROUTES.has(name)) ||
  ((isSetSessionPath(path) || isMyQuestionsPath(path)) && PRACTICE_ROUTES.has(name))
const ORIGIN_ROUTES = new Set(['History', 'PracticeSetSession', 'MyQuestions', 'ExamEditor'])

/** The message key naming where `path` leads; null for the records list. */
export function returnLabelKey(path) {
  if (isSetSessionPath(path)) return 'sets.back-to-set'
  if (!isMyQuestionsPath(path)) return null
  return path.startsWith('/my-questions/') ? 'authoring.back-to-editor' : 'authoring.back-to-my-questions'
}

// Keep the source on the browser entry so a reload, suite part change or
// visit to another review in the same chain can still exit to the list.
export function installHistoryReturn(router) {
  let current = null
  router.afterEach((to, from, failure) => {
    if (failure) return
    const state = window.history.state || {}
    const { position } = state
    if (current && position === current.position + 1 && state.back === from.fullPath) {
      const origin = ORIGIN_ROUTES.has(from.name)
        ? { path: from.fullPath, position: current.position }
        : current.origin
      if (origin && returnsFrom(to.name, origin.path) && !state.practiceHistoryOrigin) {
        window.history.replaceState({ ...state, practiceHistoryOrigin: origin }, '')
      }
    }
    const origin = window.history.state?.practiceHistoryOrigin
    current = { position, origin: returnsFrom(to.name, origin?.path) ? origin : null }
  })
}

/** Where this page was opened from: the records list, a set run or My questions. */
export function historyReturnPath(route) {
  if (!route || typeof window === 'undefined') return null
  void route.fullPath
  const state = window.history.state
  const path = state?.practiceHistoryOrigin?.path
  if (returnsFrom(route.name, path)) return path
  return !state?.replaced && returnsFrom(route.name, state?.back) ? state.back : null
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
