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
  content: { installing: false, downloadedBytes: 0, totalBytes: 0, results: [] },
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
  if (state.app.installing || state.app.restarting || state.content.installing) return
  state.message = state.status ? statusCopy(state.status) : t('updates.no-update-check-yet')
})

async function check() {
  if (state.app.restarting) return state.status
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

async function installContent() {
  if (state.content.installing || state.app.restarting) return
  state.content.installing = true
  state.content.results = []
  state.content.downloadedBytes = 0
  state.content.totalBytes = 0
  const onEvent = new Channel()
  onEvent.onmessage = (event) => {
    state.content.downloadedBytes = Number(event?.downloadedBytes || 0)
    state.content.totalBytes = Number(event?.totalBytes || 0)
    if (event?.message) state.message = formatUiError(event.message, 'native.ota-downloading')
  }
  try {
    const results = await invokeCommand('ota_install_content', { onEvent })
    state.content.results = results || []
    const failed = state.content.results.filter((item) => !item.ok)
    state.message = failed.length
      ? [...new Set(failed.map(item => formatUiError(item.message, 'native.ota-bank-install-failed')))].join(' · ')
      : t('updates.question-bank-updated-no-restart-needed')
    if (state.content.results.some((item) => item.ok) && typeof window !== 'undefined') {
      window.dispatchEvent(new CustomEvent('ielts:content-updated', { detail: state.content.results }))
    }
    await check()
    // Availability is separate from the outcome of the install we just ran.
    if (failed.length) state.message = [...new Set(failed.map(item => formatUiError(item.message, 'native.ota-bank-install-failed')))].join(' · ')
  } catch (error) {
    state.message = t('updates.question-bank-update-failed-the-current-bank', { p0: (errorText(error)) })
  } finally {
    state.content.installing = false
  }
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
  if (state.app.installing || state.app.preparedVersion) return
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
  if (state.checking || state.content.installing || state.app.installing || state.app.restarting || !state.app.preparedVersion) return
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
      if (state.checking || state.content.installing || state.app.installing || state.app.restarting || state.app.preparedVersion) return
      const remaining = readTime(LAST_CHECK_KEY) + STARTUP_INTERVAL_MS - Date.now()
      if (remaining > 0 && remaining <= STARTUP_INTERVAL_MS) {
        delay = remaining
        return
      }
      const previousStatus = state.status
      const status = await fetchStatus()
      writeTime(LAST_CHECK_KEY, Date.now())
      if (state.status !== previousStatus || state.checking || state.content.installing || state.app.installing || state.app.restarting || state.app.preparedVersion) return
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
    check,
    installContent,
    installApp,
    pauseDownload,
    restart,
    openDownloadPage,
    scheduleStartupCheck,
    dismissPrompt,
    snoozePrompt
  }
}
