import { onBeforeUnmount, onMounted } from 'vue'
import { listen } from '@tauri-apps/api/event'
import { isTauriRuntime } from '@/api/tauri-bridge.js'
import { isLanMode } from '@/utils/lan-mode.js'

const SYNC_EVENT = 'device-sync-applied'

/**
 * Run `reload` when the host reports that background device sync changed the
 * database (desktop only). Bursts collapse into one reload after `debounceMs`.
 * While `busy()` is true the reload waits (re-checked every `retryMs`) and runs
 * once it turns false, unless `defer` is false, which drops it. Returns the unsubscribe function.
 * `reload` must refresh data in place: no loading state, no scroll or focus reset.
 */
export function startDeviceSyncRefresh(reload, {
  busy = () => false, debounceMs = 400, retryMs = 750, defer = true,
  subscribe = listen, enabled = () => isTauriRuntime() && !isLanMode()
} = {}) {
  if (!enabled()) return () => {}
  let timer = null
  let stopped = false

  function run() {
    timer = null
    if (stopped) return
    if (busy()) {
      if (defer) timer = setTimeout(run, retryMs)
      return
    }
    void Promise.resolve().then(reload).catch(() => {})
  }
  function schedule() {
    clearTimeout(timer)
    if (debounceMs > 0) timer = setTimeout(run, debounceMs)
    else run()
  }

  const subscription = Promise.resolve().then(() => subscribe(SYNC_EVENT, schedule)).catch(() => null)
  return () => {
    stopped = true
    clearTimeout(timer)
    subscription.then(off => off?.())
  }
}

export function useDeviceSyncRefresh(reload, options) {
  let stop = () => {}
  onMounted(() => { stop = startDeviceSyncRefresh(reload, options) })
  onBeforeUnmount(() => stop())
}
