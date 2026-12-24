import assert from 'node:assert/strict'
import { test } from 'node:test'
import { isLanMode, lanBlocksNavKey, lanBlocksRoute } from '../../../apps/writing-vue/src/utils/lan-mode.js'
import { NAV_ITEMS } from '../../../apps/writing-vue/src/config/nav-items.js'

test('the desktop is not in LAN mode and nothing is gated', () => {
  assert.equal(isLanMode(), false)
  assert.equal(lanBlocksRoute('Settings'), false)
  assert.equal(lanBlocksNavKey('settings'), false)
  assert.ok(NAV_ITEMS.some(item => item.key === 'settings'))
})

test('LAN mode gates the settings route and nav entry only', () => {
  globalThis.window = { __LAN_MODE__: true }
  try {
    assert.equal(isLanMode(), true)
    assert.equal(lanBlocksRoute('Settings'), true)
    assert.equal(lanBlocksRoute('History'), false)
    assert.equal(lanBlocksNavKey('settings'), true)
    assert.equal(lanBlocksNavKey('history'), false)
  } finally {
    delete globalThis.window
  }
})

test('the nav catalog built in LAN mode has no settings entry', async () => {
  globalThis.window = { __LAN_MODE__: true }
  try {
    const lan = await import('../../../apps/writing-vue/src/config/nav-items.js?lan-mode')
    assert.equal(lan.NAV_ITEMS.some(item => item.key === 'settings'), false)
    assert.ok(lan.NAV_ITEMS.some(item => item.key === 'overview'))
    const vocabulary = lan.NAV_ITEMS.find(item => item.key === 'vocabulary').sub.map(item => item.key)
    assert.deepEqual(vocabulary, ['study', 'dictation', 'words'])
  } finally {
    delete globalThis.window
  }
})

const lan = await import('../../../apps/writing-vue/src/utils/lan-mode.js')

test('on the desktop nothing is hidden, whatever the name', () => {
  assert.equal(globalThis.window, undefined)
  for (const feature of lan.LAN_HIDDEN_FEATURES) assert.equal(lan.lanHides(feature), false, feature)
  for (const name of lan.LAN_BLOCKED_ROUTE_NAMES) assert.equal(lan.lanBlocksRoute(name), false, name)
  for (const key of lan.LAN_BLOCKED_NAV_KEYS) assert.equal(lan.lanBlocksNavKey(key), false, key)
  for (const source of lan.LAN_BLOCKED_SOURCES) assert.equal(lan.lanBlocksSource(source), false, source)
  const options = [{ value: 'idictation' }, { value: 'idictation-exam' }, { value: 'x' }]
  assert.deepEqual(lan.lanSources(options), options)
  assert.equal(lan.lanSource('idictation'), 'idictation')
  assert.equal(lan.lanBlocksProvider('idictation-exam'), false)
})

test('in LAN mode idictation, bulk history, vocab restore and clear-list are hidden, the rest is not', () => {
  globalThis.window = { __LAN_MODE__: true }
  try {
    for (const feature of ['idictation', 'history-bulk', 'vocab-restore', 'vocab-clear-list', 'agent-review', 'tour', 'expressions']) {
      assert.equal(lan.lanHides(feature), true, feature)
    }
    assert.equal(lan.lanHides('something-else'), false)
    for (const name of ['Settings', 'IdictationSpeaking']) assert.equal(lan.lanBlocksRoute(name), true, name)
    assert.equal(lan.lanBlocksRoute('Vocabulary'), false)

    const options = [{ value: 'idictation' }, { value: 'idictation-exam' }, { value: 'idictation-jijing' }, { value: 'jiufen' }]
    assert.deepEqual(lan.lanSources(options).map(o => o.value), ['jiufen'])
    assert.equal(lan.lanSource('idictation-exam'), 'all')
    assert.equal(lan.lanSource('jiufen'), 'jiufen')
    assert.equal(lan.lanBlocksProvider('idictation-jijing'), true)
    assert.equal(lan.lanBlocksProvider('jiufen'), false)
    assert.equal(lan.lanRefusalMessage(), '请在电脑端使用')
    assert.equal(lan.lanSettingsHint(), '请在电脑端的设置中完成')
  } finally {
    delete globalThis.window
  }
})
