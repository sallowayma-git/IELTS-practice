import { NAV_ITEMS } from '../config/nav-items.js'

// Lazy route chunks are fetched ahead of the click so a route change never
// shows a gap while its module downloads and evaluates.

const warmed = new Set()

function warm(router, location) {
  let resolved
  try { resolved = router.resolve(location) } catch { return }
  for (const record of resolved.matched) {
    const loader = record.components?.default
    if (typeof loader !== 'function' || '__vccOpts' in loader || warmed.has(loader)) continue
    warmed.add(loader)
    Promise.resolve(loader()).catch(() => warmed.delete(loader))
  }
}

function navTargets() {
  return NAV_ITEMS.flatMap((item) => [item.to, ...(item.sub ?? []).map((sub) => sub.to)])
}

const idle = (fn) => (typeof requestIdleCallback === 'function'
  ? requestIdleCallback(fn, { timeout: 4000 })
  : setTimeout(fn, 1500))

export function installRoutePrefetch(router) {
  const queue = [...navTargets(), '/writing']
  const next = () => {
    const target = queue.shift()
    if (target === undefined) return
    warm(router, target)
    idle(next)
  }
  idle(next)

  // Hover / keyboard focus on a nav link is the strongest "about to click" signal.
  const intent = (event) => {
    const link = event.target instanceof Element ? event.target.closest('a[href^="#/"]') : null
    if (link) warm(router, link.getAttribute('href').slice(1))
  }
  document.addEventListener('pointerover', intent, { passive: true })
  document.addEventListener('focusin', intent)
}
