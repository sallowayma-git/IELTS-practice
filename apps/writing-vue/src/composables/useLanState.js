import { readonly, shallowRef } from 'vue'
import { listen } from '@tauri-apps/api/event'
import { isTauriRuntime } from '@/api/tauri-bridge.js'
import { disconnectLan, getLanStatus, resolveLanPair, startLan, stopLan } from '@/api/lan-client.js'
import { isLanMode } from '@/utils/lan-mode.js'

// One shared view of the tablet server. The host emits `lan-state` on every
// change; the UI refetches lan_status. Desktop only: the tablet itself never
// subscribes (the host would refuse the commands anyway).

const status = shallowRef(null)
const error = shallowRef('')
let users = 0
let unlisten = null
let revision = 0

const enabled = () => isTauriRuntime() && !isLanMode()

async function refresh() {
  if (!enabled()) return
  await apply(getLanStatus).catch(() => {})
}

async function apply(call) {
  // A notification can overtake the command response. Never let an older
  // snapshot turn a connected tablet back into a pending request.
  const current = ++revision
  try {
    const next = await call()
    if (current !== revision) return
    status.value = next
    error.value = ''
  } catch (cause) {
    if (current === revision) error.value = cause?.message || String(cause)
    throw cause
  }
}

/** Start following the host. Pair every retain() with a release(). */
function retain() {
  users += 1
  if (users > 1 || !enabled()) return
  listen('lan-state', () => refresh()).then((off) => {
    if (users === 0 || unlisten) off()
    else {
      unlisten = off
      void refresh()
    }
  }).catch(() => refresh())
}

function release() {
  users = Math.max(0, users - 1)
  if (users > 0) return
  const off = unlisten
  unlisten = null
  if (off) off()
}

export function useLanState() {
  return {
    status: readonly(status),
    error: readonly(error),
    retain,
    release,
    refresh,
    start: () => apply(startLan),
    stop: () => apply(stopLan),
    resolvePair: (id, approved) => apply(() => resolveLanPair(id, approved)),
    disconnect: () => apply(disconnectLan)
  }
}
