import { isTauri } from '@tauri-apps/api/core'
import { getCurrentWindow } from '@tauri-apps/api/window'
import { onMounted, onBeforeUnmount } from 'vue'
import { onBeforeRouteLeave, onBeforeRouteUpdate } from 'vue-router'
import { isLanMode } from '@/utils/lan-mode.js'

const closeGuards = new Set()
let closeListener
let closing = false

async function flushBeforeClose(event) {
  if (closing) {
    event.preventDefault()
    return
  }
  closing = true
  try {
    for (const flush of closeGuards) {
      if (await flush() === false) event.preventDefault()
    }
  } catch {
    event.preventDefault()
  } finally {
    closing = false
  }
}

export function useDraftLeaveGuard(flush, changesDraft = () => true, onVisibilityChange) {
  onBeforeRouteLeave(flush)
  onBeforeRouteUpdate((to, from) => changesDraft(to, from) ? flush(to, from) : undefined)

  // A tablet browser has no close request; backgrounding the tab is the last chance to save.
  const visibilityChanged = () => {
    const hidden = document.visibilityState === 'hidden'
    if (onVisibilityChange) void Promise.resolve(onVisibilityChange(hidden)).catch(() => {})
    else if (hidden) void Promise.resolve(flush()).catch(() => {})
  }

  onMounted(() => {
    if (isLanMode()) {
      document.addEventListener('visibilitychange', visibilityChanged)
      if (onVisibilityChange && document.visibilityState === 'hidden') visibilityChanged()
    }
    if (!isTauri()) return
    closeGuards.add(flush)
    closeListener ??= getCurrentWindow().onCloseRequested(flushBeforeClose).catch(failure => {
      closeListener = undefined
      console.warn('无法监听窗口关闭以保存草稿', failure)
    })
  })
  onBeforeUnmount(() => {
    closeGuards.delete(flush)
    document.removeEventListener('visibilitychange', visibilityChanged)
  })
}
