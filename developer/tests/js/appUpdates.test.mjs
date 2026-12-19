import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { test } from 'node:test'
import { formatUiError, t, uiLocale } from '../../../apps/writing-vue/src/i18n/index.js'

// Execute the production composable with only its external dependencies mocked.
const source = readFileSync(new URL('../../../apps/writing-vue/src/composables/useAppUpdates.js', import.meta.url), 'utf8')
  .replace(/^import .*$/gm, '')
  .replace(/^export /gm, '')

function harness(invokeCommand, storage = new Map(), lan = false) {
  const timers = []
  const events = []
  const delays = []
  const window = {
    localStorage: { getItem: key => storage.get(key), setItem: (key, value) => storage.set(key, value) },
    setTimeout(fn, delay) { timers.push(fn); delays.push(delay) },
    dispatchEvent: (event) => events.push(event)
  }
  const updates = new Function(
    'computed', 'reactive', 'watch', 'Channel', 'invokeCommand', 'isTauriRuntime', 'window',
    'CustomEvent', 't', 'formatUiError', 'uiLocale', 'isLanMode', source + '\nreturn useAppUpdates()'
  )(
    (fn) => ({ get value() { return fn() } }),
    (value) => value, () => {}, class {}, invokeCommand, () => true, window,
    class { constructor(type, options) { this.type = type; this.detail = options.detail } },
    t, formatUiError, uiLocale, () => lan
  )
  return { updates, timers, delays, events }
}
const available = {
  configured: true, app: { tier: 'upToDate' },
  content: [{ id: 'reading', state: 'available' }],
  message: 'A content update is available'
}

function routeGuard(updates) {
  const main = readFileSync(new URL('../../../apps/writing-vue/src/main.js', import.meta.url), 'utf8')
  const registration = main.slice(main.indexOf('router.beforeResolve('), main.indexOf('installHistoryReturn(router)'))
  let guard
  new Function('router', 'useAppUpdates', registration)({ beforeResolve(fn) { guard = fn } }, () => updates)
  return () => guard({ name: 'PracticeReading' }, { name: 'Settings' })
}

test('leaving before the first progress event cancels the exact transfer even if already ready', async () => {
  const decisions = []
  let notify, finish
  const { updates, events } = harness(async (command, args) => {
    if (command === 'ota_install_content') {
      notify = args.onEvent.onmessage
      return new Promise(resolve => { finish = resolve })
    }
    decisions.push([command, args])
    return true
  })
  updates.state.status = available
  const operation = updates.installContent()
  assert.equal(updates.state.content.downloading, true)
  assert.equal(updates.state.content.installing, false)
  assert.equal(routeGuard(updates)(), true)
  assert.equal(updates.state.content.cancelling, true)
  notify({ transferId: 'first', stage: 'ready' })
  notify({ transferId: 'first', stage: 'downloading', message: 'stale' })
  await updates.cancelContent()
  finish([])
  await operation
  assert.deepEqual(decisions, [['ota_content_control', { transferId: 'first', action: 'cancel' }]])
  assert.equal(updates.contentBusy.value, false)
  assert.equal(updates.state.message, t('updates.content-download-cancelled'))
  assert.equal(updates.state.status, available)
  assert.deepEqual(events, [])
})

test('cancel during the second pack cannot install the first or affect a later transfer', async () => {
  const pending = []
  const controls = []
  const { updates, events } = harness(async (command, args) => {
    if (command === 'ota_install_content') {
      return new Promise(resolve => pending.push({ notify: args.onEvent.onmessage, resolve }))
    }
    controls.push([command, args])
    return true
  })
  const first = updates.installContent()
  pending[0].notify({ id: 'reading', transferId: 'a', stage: 'verifying' })
  pending[0].notify({ id: 'writing-topics', transferId: 'a', stage: 'downloading' })
  await updates.cancelContent()
  assert.equal(updates.leaveUpdates(), true)
  pending[0].notify({ transferId: 'a', stage: 'ready' })
  pending[0].resolve([])
  await first
  const second = updates.installContent()
  pending[1].notify({ transferId: 'b', stage: 'downloading', downloadedBytes: 3, totalBytes: 4 })
  pending[0].notify({ transferId: 'a', stage: 'ready' })
  pending[1].notify({ transferId: 'a', stage: 'ready' })
  assert.equal(updates.contentProgressPercent.value, 75)
  assert.equal(updates.state.content.installing, false)
  await updates.cancelContent()
  pending[1].resolve([])
  await second
  assert.deepEqual(controls, [
    ['ota_content_control', { transferId: 'a', action: 'cancel' }],
    ['ota_content_control', { transferId: 'b', action: 'cancel' }]
  ])
  assert.deepEqual(events, [])
})

test('only activation blocks navigation and the lock precedes the acknowledgement', async () => {
  let notify, complete, refresh
  const controls = []
  const { updates, events } = harness(async (command, args) => {
    if (command === 'ota_install_content') {
      notify = args.onEvent.onmessage
      return new Promise(resolve => { complete = resolve })
    }
    if (command === 'ota_check') return new Promise(resolve => { refresh = resolve })
    controls.push([command, args, updates.state.content.installing])
    return true
  })
  const leave = routeGuard(updates)
  const operation = updates.installContent()
  updates.state.app.preparedVersion = '2.0.0'
  await updates.restart()
  await updates.installContent()
  notify({ transferId: 'active', stage: 'verifying' })
  assert.equal(updates.state.content.installing, false)
  notify({ transferId: 'active', stage: 'ready' })
  notify({ transferId: 'active', stage: 'ready' })
  assert.equal(leave(), false)
  await updates.cancelContent()
  assert.deepEqual(controls, [['ota_content_control', { transferId: 'active', action: 'install' }, true]])
  notify({ transferId: 'active', stage: 'cleanup' })
  assert.equal(updates.contentBusy.value, true)
  assert.equal(leave(), true)
  assert.equal(controls.length, 1)
  complete([{ id: 'reading', ok: true }])
  await new Promise(setImmediate)
  assert.equal(updates.state.checking, true)
  assert.equal(updates.contentBusy.value, false)
  assert.equal(leave(), true)
  assert.equal(events.length, 1)
  refresh(available)
  await operation
  updates.state.app.restarting = true
  assert.equal(leave(), false)
})

test('an unavailable signed policy never falls back to an unverified OTA offer', async () => {
  const calls = []
  const { updates } = harness(async (command) => {
    calls.push(command)
    if (command === 'ota_check') throw new Error('signed channel unavailable')
    return { updateAvailable: true, latestVersion: '0.3.0' }
  })
  updates.state.status = { ...available, app: { tier: 'ota', latestVersion: '0.2.0' } }
  await updates.check()
  assert.deepEqual(calls, ['ota_check'])
  assert.equal(updates.state.status, null)
  assert.equal(updates.hasActionable.value, false)
  assert.match(updates.state.message, /signed channel unavailable/)
})

test('a successful availability refresh preserves a failed install result', async () => {
  const calls = []
  const { updates } = harness(async (command) => {
    calls.push(command)
    if (command === 'ota_install_content') return [{ id: 'reading', ok: false, message: 'Checksum failed' }]
    return available
  })
  await updates.installContent()
  assert.deepEqual(calls, ['ota_install_content', 'ota_check'])
  assert.equal(updates.state.message, 'Checksum failed')
  assert.equal(updates.availableContent.value.length, 1)
  assert.equal(updates.state.content.installing, false)
})

test('partial success preserves errors and notifies content consumers', async () => {
  const { updates, events } = harness(async (command) => {
    if (command === 'ota_install_content') return [
      { id: 'reading', ok: true, message: 'Installed' },
      { id: 'writing-topics', ok: false, message: 'Import failed' }
    ]
    return available
  })
  await updates.installContent()
  assert.equal(updates.state.message, 'Import failed')
  assert.equal(events.length, 1)
  assert.equal(events[0].type, 'ielts:content-updated')
})

test('an availability network failure does not hide the install failure', async () => {
  const { updates } = harness(async (command) => {
    if (command === 'ota_install_content') return [{ id: 'reading', ok: false, message: 'Checksum failed' }]
    throw new Error('Offline')
  })
  await updates.installContent()
  assert.equal(updates.state.message, 'Checksum failed')
})

test('disabled and unreadable preferences prevent background network calls', async () => {
  for (const preference of [async () => false, async () => { throw new Error('settings unavailable') }]) {
    let calls = 0
    const { updates, timers } = harness(async () => { calls += 1 })
    updates.scheduleStartupCheck(preference)
    await timers[0]()
    assert.equal(calls, 0)
  }
})

test('downloading pins the offered version and applying needs a separate user action', async () => {
  const calls = []
  const { updates } = harness(async (command, args) => {
    calls.push([command, args?.expectedVersion])
    return command === 'install_update' ? { requiresRestart: true, latestVersion: '1.2.0' } : null
  })
  updates.state.status = { app: { tier: 'ota', latestVersion: '1.2.0' } }
  await updates.restart()
  await Promise.all([updates.installApp(), updates.installApp()])
  assert.deepEqual(calls, [['install_update', '1.2.0']])
  assert.equal(updates.state.app.preparedVersion, '1.2.0')
  await updates.restart()
  assert.equal(calls[1][0], 'restart_after_update')
})

test('pausing a range transfer cannot stage an installer and resume pins the same version', async () => {
  let finish
  const { updates } = harness(async (command, args) => {
    if (command === 'pause_update_download') return finish({ stage: 'paused' })
    assert.equal(command, 'install_update')
    assert.equal(args.expectedVersion, '1.2.0')
    if (finish) return { requiresRestart: true, latestVersion: '1.2.0' }
    args.onEvent.onmessage({ stage: 'chunks', downloadedBytes: 12, contentLength: 24 })
    return new Promise(resolve => { finish = resolve })
  })
  updates.state.status = { app: { tier: 'ota', latestVersion: '1.2.0' } }
  const transfer = updates.installApp()
  assert.equal(updates.state.app.canPause, true)
  await updates.pauseDownload()
  await transfer
  assert.equal(updates.state.app.preparedVersion, null)
  assert.equal(updates.state.app.pausedVersion, '1.2.0')
  assert.equal(updates.state.app.canPause, false)
  await updates.installApp()
  assert.equal(updates.state.app.preparedVersion, '1.2.0')
  assert.equal(updates.state.app.pausedVersion, null)
})

test('a periodic check and a concurrent manual check share one request', async () => {
  let resolve
  let calls = 0
  const { updates, timers, delays } = harness(() => {
    calls++
    return new Promise(done => { resolve = done })
  })
  updates.scheduleStartupCheck()
  const automatic = timers[0]()
  await Promise.resolve()
  const manual = updates.check()
  resolve(available)
  await Promise.all([automatic, manual])
  assert.equal(calls, 1)
  assert.equal(timers.length, 2)
  assert.equal(delays[1], 6 * 60 * 60 * 1000)
})

test('snoozing survives a relaunch and newer versions stay visible to manual checks', async () => {
  const storage = new Map()
  const first = harness(async () => available, storage)
  first.updates.snoozePrompt()
  const newer = { ...available, app: { tier: 'ota', latestVersion: '2.0.0' } }
  const next = harness(async () => newer, storage)
  next.updates.scheduleStartupCheck()
  await next.timers[0]()
  assert.equal(next.updates.state.promptVisible, false)
  assert.deepEqual(await next.updates.check(), newer)
})

test('manual recheck can retire a prepared package while offline checks preserve it', async () => {
  let online = false
  const { updates } = harness(async () => {
    if (!online) throw new Error('offline')
    return { ...available, app: { tier: 'ota', latestVersion: '3.0.0' }, preparedVersion: null }
  })
  updates.state.app.preparedVersion = '2.0.0'
  await updates.check()
  assert.equal(updates.state.app.preparedVersion, '2.0.0')
  online = true
  await updates.check()
  assert.equal(updates.state.app.preparedVersion, null)
  assert.equal(updates.state.status.app.latestVersion, '3.0.0')
})

test('applying a revoked package clears it and immediately shows the refreshed install tier', async () => {
  const refreshed = {
    ...available,
    app: { tier: 'reinstall', latestVersion: '2.0.0' },
    downloadPages: [{ index: 0, label: 'GitHub' }],
    preparedVersion: null,
    message: '新版本 2.0.0 需要重新安装。'
  }
  const { updates } = harness(async (command) => {
    assert.equal(command, 'restart_after_update')
    return refreshed
  })
  updates.state.app.preparedVersion = '2.0.0'
  updates.state.app.downloadedBytes = 100
  updates.state.app.contentLength = 100
  await updates.restart()
  assert.equal(updates.state.app.preparedVersion, null)
  assert.equal(updates.state.app.restarting, false)
  assert.equal(updates.appProgressPercent.value, null)
  assert.equal(updates.appTier.value, 'reinstall')
  assert.deepEqual(updates.state.status.downloadPages, refreshed.downloadPages)
  assert.match(updates.state.message, /已移除失效的安装包/)
})

test('reinstall download requests use the version shown in the dialog', async () => {
  const calls = []
  const { updates } = harness(async (command, args) => {
    calls.push([command, args])
    throw new Error('更新版本已变化，请重新检查更新。')
  })
  await updates.openDownloadPage()
  updates.state.status = { app: { tier: 'reinstall', latestVersion: '2.0.0' } }
  await updates.openDownloadPage(1)
  assert.deepEqual(calls, [['ota_open_download_page', { index: 1, expectedVersion: '2.0.0' }]])
  assert.match(updates.state.message, /重新检查更新/)
})

test('an offline final check keeps the package and permits a later install attempt', async () => {
  let calls = 0
  const { updates } = harness(async (command) => {
    assert.equal(command, 'restart_after_update')
    if (++calls === 1) throw new Error('offline')
    return null
  })
  updates.state.app.preparedVersion = '2.0.0'
  await updates.restart()
  assert.equal(updates.state.app.preparedVersion, '2.0.0')
  assert.equal(updates.state.app.restarting, false)
  assert.match(updates.state.message, /offline/)
  await updates.restart()
  assert.equal(calls, 2)
  assert.equal(updates.state.app.restarting, true)
})

test('an in-flight background check cannot overwrite a newer install rejection', async () => {
  let finishCheck
  const refreshed = { ...available, app: { tier: 'reinstall', latestVersion: '2.0.0' } }
  const { updates, timers } = harness(async (command) => {
    if (command === 'ota_check') return new Promise(resolve => { finishCheck = resolve })
    return refreshed
  })
  updates.scheduleStartupCheck()
  const backgroundCheck = timers[0]()
  await Promise.resolve()
  updates.state.app.preparedVersion = '2.0.0'
  await updates.restart()
  finishCheck({ ...available, app: { tier: 'ota', latestVersion: '2.0.0' } })
  await backgroundCheck
  assert.equal(updates.appTier.value, 'reinstall')
  assert.match(updates.state.message, /已移除失效的安装包/)
})

test('content installation blocks applying a prepared application package', async () => {
  let calls = 0
  const { updates } = harness(async () => { calls++ })
  updates.state.app.preparedVersion = '2.0.0'
  updates.state.content.installing = true
  await updates.restart()
  assert.equal(calls, 0)
})

test('LAN mode never schedules the startup update check', () => {
  const { updates, timers } = harness(() => { throw new Error('no network call expected') }, new Map(), true)
  updates.scheduleStartupCheck()
  assert.equal(timers.length, 0)
})
