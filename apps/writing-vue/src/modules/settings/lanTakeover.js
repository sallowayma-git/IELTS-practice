const SETTINGS_ROUTE = { path: '/settings', hash: '#settings-lan' }

/** Let the page's save guard finish before granting control to a tablet. */
export async function leaveForLan(router, isCurrent) {
  // A slow save may finish after a timeout or a disconnect.
  const removeGuard = router.beforeResolve((to) =>
    to.name !== 'Settings' || to.hash !== SETTINGS_ROUTE.hash || isCurrent())
  try {
    await router.isReady()
    if (!isCurrent()) return false
    if (router.currentRoute.value.name !== 'Settings') {
      // Vue Router resolves aborted and cancelled navigation with a failure.
      const failure = await router.push(SETTINGS_ROUTE)
      if (failure) return false
    }
    return isCurrent() && router.currentRoute.value.name === 'Settings'
  } catch {
    return false
  } finally {
    removeGuard()
  }
}
