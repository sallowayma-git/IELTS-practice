import { nextTick } from 'vue'
import { framelessRouteNames } from '../config/frameless-routes.js'

// Route changes run inside document.startViewTransition: the old page is
// frozen as an image, the new one is rendered for real, and the browser
// cross-fades between them while the nav stays put (styles/route-motion.css).
// Without the API App.vue falls back to a Vue <transition>.

export const supportsViewTransitions = typeof document !== 'undefined'
  && typeof document.startViewTransition === 'function'

const MOTION_ATTR = 'data-route-motion'
// Never keep navigation or the frozen frame waiting longer than this.
const START_LIMIT_MS = 400
const SETTLE_LIMIT_MS = 1200
// Query keys that switch an in-page section (library tabs, history sections).
const SECTION_KEYS = ['view', 'section']
// Question-bank routes: moving between them is a tab switch, not a page change.
const LIBRARY_PATHS = new Set(['/', '/topics', '/listening'])

function reducedMotion() {
  return typeof window.matchMedia === 'function' && window.matchMedia('(prefers-reduced-motion: reduce)').matches
}

function queryValue(route, key) {
  const value = route.query[key]
  return String(Array.isArray(value) ? value[0] ?? '' : value ?? '')
}

/** 'full' | 'light' | null (no transition). */
export function classifyRouteChange(to, from) {
  if (!from.name || framelessRouteNames.has(to.name)) return null
  if (to.path === from.path) {
    return SECTION_KEYS.some((key) => queryValue(to, key) !== queryValue(from, key)) ? 'light' : null
  }
  return LIBRARY_PATHS.has(to.path) && LIBRARY_PATHS.has(from.path) ? 'light' : 'full'
}

export function installPageTransitions(router) {
  if (!supportsViewTransitions) return
  const root = document.documentElement
  let settle = null // resolves the active transition's "DOM is updated" promise

  const finish = () => {
    settle?.()
    settle = null
  }
  router.afterEach(finish)
  router.onError(finish)

  router.beforeResolve((to, from) => {
    const kind = classifyRouteChange(to, from)
    if (!kind || reducedMotion() || document.hidden) return true
    return new Promise((proceed) => {
      const domUpdated = new Promise((resolve) => { settle = resolve })
      root.setAttribute(MOTION_ATTR, kind)
      const transition = document.startViewTransition(async () => {
        proceed(true)
        await Promise.race([domUpdated.then(nextTick), new Promise((r) => setTimeout(r, SETTLE_LIMIT_MS))])
      })
      transition.ready.catch(() => {})
      transition.finished.catch(() => {}).then(() => root.removeAttribute(MOTION_ATTR))
      setTimeout(() => proceed(true), START_LIMIT_MS)
    })
  })
}
