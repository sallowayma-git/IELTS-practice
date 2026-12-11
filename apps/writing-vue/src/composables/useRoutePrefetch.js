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

export function installRoutePrefetch(router) {
  // Hover / keyboard focus on a nav link is the strongest "about to click" signal.
  const intent = (event) => {
    const link = event.target instanceof Element ? event.target.closest('a[href^="#/"]') : null
    if (link) warm(router, link.getAttribute('href').slice(1))
  }
  document.addEventListener('pointerover', intent, { passive: true })
  document.addEventListener('focusin', intent)
}
