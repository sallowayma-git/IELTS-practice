import { t, formatUiError, uiLocale } from '@/i18n/index.js'
/**
 * Tiered OTA state shared by the settings dialog and the startup prompt.
 *
 * - content: signed question-bank packs, applied live (no restart);
 * - app: signed in-place update (Rust core + frontend + sidecar), restart;
 * - reinstall: the release cannot be applied in place, open a download page.
 */
import { computed, reactive, watch } from 'vue'
import { Channel } from '@tauri-apps/api/core'
import { invokeCommand, isTauriRuntime } from '@/api/tauri-bridge.js'
import { isLanMode } from '@/utils/lan-mode.js'

const STARTUP_DELAY_MS = 8000
const STARTUP_INTERVAL_MS = 6 * 60 * 60 * 1000
const SNOOZE_MS = 72 * 60 * 60 * 1000
const SNOOZE_KEY = 'ielts.ota.snoozeUntil'
const LAST_CHECK_KEY = 'ielts.ota.lastStartupCheck'
/** frontend-preferences key: false turns the background startup check off. */
export const AUTO_CHECK_KEY = 'otaAutoCheck'

const state = reactive({
  checking: false,
  status: null,
  message: t('updates.no-update-check-yet'),
  app: { installing: false, restarting: false, preparedVersion: null, downloadedBytes: 0, contentLength: null,
    canPause: false, pausedVersion: null },
  content: { downloading: false, cancelling: false, installing: false, cleaning: false,
    downloadedBytes: 0, totalBytes: 0, results: [] },
  promptVisible: false
})

const appTier = computed(() => state.status?.app?.tier || 'upToDate')
const availableContent = computed(() =>
  (state.status?.content || []).filter((item) => item.state === 'available')
)
const hasActionable = computed(
  () => appTier.value !== 'upToDate' || availableContent.value.length > 0
)
const appProgressPercent = computed(() => percent(state.app.downloadedBytes, state.app.contentLength))
const contentBusy = computed(() => state.content.downloading || state.content.installing || state.content.cleaning)
const contentProgressPercent = computed(() => percent(state.content.downloadedBytes, state.content.totalBytes))

function percent(done, total) {
  if (!total) return null
  return Math.min(100, Math.round((Number(done) / Number(total)) * 100))
}

function errorText(error) {
  return formatUiError(error)
}

let pendingCheck = null

function fetchStatus() {
  if (!pendingCheck) {
    pendingCheck = invokeCommand('ota_check').then((status) => {
      if (typeof status?.configured !== 'boolean') throw new Error(t('updates.the-update-service-returned-an-unrecognized-response'))
      return status
    }).finally(() => { pendingCheck = null })
  }
  return pendingCheck
}

function statusCopy(status) {
  if (uiLocale.value !== 'en-US') return status.message || ''
  if (!status.configured) return t('native.ota-unconfigured')
  if (status.app?.tier === 'ota' || status.app?.tier === 'reinstall') {
    const key = status.app.tier === 'ota' ? 'updates.version-is-available' : 'updates.version-requires-a-reinstall'
    return t(key, { p0: status.app.latestVersion })
  }
  const available = (status.content || []).filter(item => item.state === 'available').length
  return t(available ? 'native.ota-new-content' : 'native.ota-current')
}

function showStatus(status) {
  const retired = state.app.preparedVersion && !status.preparedVersion
  state.status = status
  state.app.preparedVersion = status.preparedVersion || null
  if (status.app?.latestVersion !== state.app.pausedVersion) state.app.pausedVersion = null
  if (retired) {
    state.app.downloadedBytes = 0
    state.app.contentLength = null
  }
  state.message = `${retired ? t('updates.removed-an-invalid-installer') : ''}${statusCopy(status)}`
}

watch(uiLocale, () => {
  if (state.app.installing || state.app.restarting || contentBusy.value) return
  state.message = state.status ? statusCopy(state.status) : t('updates.no-update-check-yet')
})

async function check() {
  if (state.app.restarting || contentBusy.value) return state.status
  state.checking = true
  try {
    showStatus(await fetchStatus())
  } catch (error) {
    state.status = null
    state.message = t('updates.update-check-failed', { p0: (errorText(error)) })
  } finally {
    state.checking = false
  }
  return state.status
}

let activeContent = null

function sendContentDecision(transfer) {
  if (!transfer.id || transfer.decision) return transfer.decision
  const action = transfer.cancelled ? 'cancel' : 'install'
  transfer.decision = invokeCommand('ota_content_control', { transferId: transfer.id, action })
    .catch(error => {
      // Without a positive acknowledgement the host discards the staging
      // directories. Only the original command can finish this transfer.
      if (activeContent === transfer && !transfer.cancelled) state.message = errorText(error)
    })
  return transfer.decision
}

function cancelContent() {
  const transfer = activeContent
  if (!transfer || !state.content.downloading) return
  transfer.cancelled = true
  state.content.cancelling = true
  state.message = t('updates.content-download-cancelled')
  // If the first progress event has not arrived yet, it will send this
  // decision as soon as the host supplies the transfer ID.
  return sendContentDecision(transfer)
}

function leaveUpdates() {
  if (state.content.installing || state.app.restarting) return false
  void cancelContent()
  return true
}

function contentProgress(transfer, event) {
  if (activeContent !== transfer || !event?.transferId || state.content.cleaning) return
  transfer.id ||= event.transferId
  if (transfer.id !== event.transferId) return
  if (state.content.installing) {
    if (event.stage === 'cleanup') {
      state.content.cleaning = true
      state.content.installing = false
    }
    return
  }
  if (transfer.cancelled) {
    void sendContentDecision(transfer)
    return
  }
  state.content.downloadedBytes = Number(event.downloadedBytes || 0)
  state.content.totalBytes = Number(event.totalBytes || 0)
  if (event.stage === 'ready') {
    // Acquire the route and dialog guard before allowing the host to write.
    state.content.installing = true
    state.content.downloading = false
    state.message = t('settings.updating')
    void sendContentDecision(transfer)
  } else if (event.stage === 'verifying') {
    state.message = t('updates.preparing-content')
  } else if (event.message) {
    state.message = formatUiError(event.message, 'native.ota-downloading')
  }
}

async function installContent() {
  if (contentBusy.value || state.checking || state.app.installing || state.app.restarting) return
  const transfer = { id: null, cancelled: false, decision: null }
  const onEvent = new Channel()
  activeContent = transfer
  Object.assign(state.content, { downloading: true, results: [], downloadedBytes: 0, totalBytes: 0 })
  state.message = t('native.ota-downloading')
  onEvent.onmessage = event => contentProgress(transfer, event)
  try {
    const results = await invokeCommand('ota_install_content', { onEvent })
    if (transfer.cancelled) return
    state.content.results = results || []
  } catch (error) {
    if (!transfer.cancelled) state.message = t('updates.question-bank-update-failed-the-current-bank', { p0: errorText(error) })
    return
  } finally {
    onEvent.onmessage = () => {}
    activeContent = null
    Object.assign(state.content, { downloading: false, cancelling: false, installing: false, cleaning: false })
  }
  const failed = state.content.results.filter(item => !item.ok)
  const failure = [...new Set(failed.map(item => formatUiError(item.message, 'native.ota-bank-install-failed')))].join(' · ')
  if (state.content.results.some(item => item.ok)) {
    state.message = t('updates.question-bank-updated-no-restart-needed')
    if (typeof window !== 'undefined') {
      window.dispatchEvent(new CustomEvent('ielts:content-updated', { detail: state.content.results }))
    }
  }
  if (failure) state.message = failure
  await check()
  // Refresh availability outside the navigation guard without losing errors.
  if (failure) state.message = failure
}

async function pauseDownload() {
  if (!state.app.canPause) return
  try {
    await invokeCommand('pause_update_download')
  } catch (error) {
    state.message = errorText(error)
  }
}

async function installApp() {
  if (contentBusy.value || state.app.installing || state.app.preparedVersion) return
  const expectedVersion = state.status?.app?.latestVersion
  if (!expectedVersion) return
  state.app.installing = true
  state.app.pausedVersion = null
  state.app.downloadedBytes = 0
  state.app.contentLength = null
  const onEvent = new Channel()
  onEvent.onmessage = (event) => {
    state.app.canPause = event?.stage === 'chunks'
    state.app.downloadedBytes = Number(event?.downloadedBytes || 0)
    state.app.contentLength = event?.contentLength == null ? null : Number(event.contentLength)
    if (event?.message) state.message = formatUiError(event.message, 'native.ota-downloading')
  }
  try {
    const result = await invokeCommand('install_update', { onEvent, expectedVersion })
    if (result?.stage === 'paused') {
      state.app.pausedVersion = expectedVersion
      state.message = t('updates.download-paused')
      return
    }
    state.app.preparedVersion = result?.requiresRestart ? result.latestVersion : null
    state.message = result?.message ? formatUiError(result.message, 'native.ota-ready') : state.message
  } catch (error) {
    state.message = t('updates.update-download-failed', { p0: (errorText(error)) })
  } finally {
    onEvent.onmessage = () => {}
    state.app.canPause = false
    state.app.installing = false
  }
}

async function restart() {
  if (state.checking || contentBusy.value || state.app.installing || state.app.restarting || !state.app.preparedVersion) return
  state.app.restarting = true
  state.message = t('updates.verifying-the-installer-again')
  try {
    const refreshedStatus = await invokeCommand('restart_after_update')
    if (refreshedStatus) {
      showStatus(refreshedStatus)
      state.app.restarting = false
    }
  } catch (error) {
    state.message = t('updates.installation-or-restart-failed', { p0: (errorText(error)) })
    state.app.restarting = false
  }
}

async function openDownloadPage(index = 0) {
  const expectedVersion = state.status?.app?.latestVersion
  if (!expectedVersion) return
  try {
    await invokeCommand('ota_open_download_page', { index, expectedVersion })
  } catch (error) {
    state.message = t('updates.could-not-open-the-download-page', { p0: (errorText(error)) })
  }
}

function readTime(key) {
  try {
    return Number(window.localStorage.getItem(key)) || 0
  } catch {
    return 0
  }
}

function writeTime(key, time) {
  try {
    window.localStorage.setItem(key, String(time))
  } catch {
    // Storage may be unavailable. Session state still works.
  }
}

let startupScheduled = false
let snoozeUntil = 0

function scheduleStartupCheck(isEnabled = async () => true) {
  if (startupScheduled || !isTauriRuntime() || isLanMode()) return
  startupScheduled = true
  async function tick() {
    let delay = STARTUP_INTERVAL_MS
    try {
      if (!(await isEnabled())) {
        state.promptVisible = false
        return
      }
      if (state.checking || contentBusy.value || state.app.installing || state.app.restarting || state.app.preparedVersion) return
      const remaining = readTime(LAST_CHECK_KEY) + STARTUP_INTERVAL_MS - Date.now()
      if (remaining > 0 && remaining <= STARTUP_INTERVAL_MS) {
        delay = remaining
        return
      }
      const previousStatus = state.status
      const status = await fetchStatus()
      writeTime(LAST_CHECK_KEY, Date.now())
      if (state.status !== previousStatus || state.checking || contentBusy.value || state.app.installing || state.app.restarting || state.app.preparedVersion) return
      showStatus(status)
      state.promptVisible = !state.app.preparedVersion && hasActionable.value && Date.now() >= Math.max(snoozeUntil, readTime(SNOOZE_KEY))
    } catch {
      // Offline or unavailable preferences: leave manual checks available.
    } finally {
      window.setTimeout(tick, delay)
    }
  }
  window.setTimeout(tick, STARTUP_DELAY_MS)
}

function dismissPrompt() {
  state.promptVisible = false
}

function snoozePrompt() {
  snoozeUntil = Date.now() + SNOOZE_MS
  writeTime(SNOOZE_KEY, snoozeUntil)
  dismissPrompt()
}

export function useAppUpdates() {
  return {
    state,
    appTier,
    availableContent,
    hasActionable,
    appProgressPercent,
    contentProgressPercent,
    contentBusy,
    check,
    installContent,
    cancelContent,
    leaveUpdates,
    installApp,
    pauseDownload,
    restart,
    openDownloadPage,
    scheduleStartupCheck,
    dismissPrompt,
    snoozePrompt
  }
}
