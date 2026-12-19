import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import test from 'node:test'
import { createRequestGate } from '../../../apps/writing-vue/src/utils/request-gate.js'

const source = path => readFileSync(new URL('../../../apps/writing-vue/src/' + path, import.meta.url), 'utf8')
const client = source('api/client.js')
const dialog = source('modules/settings/AiConfigDialog.vue')
const repository = source('api/settings-repository.js')
const between = (text, start, end) => text.slice(text.indexOf(start), text.indexOf(end, text.indexOf(start)))

// Run the shipped dialog handlers, facade and repository against a controllable IPC boundary.
function harness(invokeCommand) {
  const settings = new Function('invokeCommand', 'unwrapCommandResponse', `
    ${between(repository, 'export async function listSettings(', 'export async function setSecret(').replaceAll('export ', '')}
    ${between(client, 'const temperatureKeys', 'export default').replace('export ', '')}
    return settings
  `)(invokeCommand, response => response)
  return new Function('settings', 'createRequestGate', `
    const ref = value => ({ value }), computed = get => ({ get value() { return get() } })
    const usesSubscription = ref(false), t = key => key, formatUiError = error => error.message
    const console = { error() {} }
    ${between(dialog, 'const modelSaving =', 'async function saveApiConfig()')}
    ${between(dialog, 'async function loadSettings(', '// The typed API Key')}
    return { settings, loadSettings, saveModelSettings, modelSettings, sectionMessages }
  `)(settings, createRequestGate)
}

const custom = { temperature_mode: 'custom', temperature_task1: 0, temperature_task2: 2 }
const rows = values => Object.entries(values).map(([key, value]) => ({ key, value }))

test('failed writes re-read the committed settings, including missing legacy keys and lost acknowledgements', async () => {
  for (const committed of [false, true]) {
    const calls = []
    let stored = { temperature_mode: 'precise', temperature_task1: '0.25' }
    const page = harness(async (command, args) => {
      calls.push(command)
      if (command === 'list_settings') return rows(stored)
      assert.deepEqual(args.cmd, custom)
      if (committed) stored = args.cmd
      throw new Error('no acknowledgement')
    })
    await page.loadSettings()
    page.modelSettings.value = { ...custom }
    await Promise.all([page.saveModelSettings(), page.saveModelSettings()])
    assert.deepEqual(calls, ['list_settings', 'save_model_temperatures', 'list_settings'])
    assert.deepEqual(page.modelSettings.value, committed ? custom
      : { temperature_mode: 'precise', temperature_task1: 0.25, temperature_task2: 0.5 })
    assert.equal(page.sectionMessages.value.model.type, 'error')
  }
})

test('invalid input never writes and failed readback hides the unsaved draft until reload', async () => {
  let reads = 0
  let saves = 0
  const page = harness(async command => {
    if (command === 'list_settings' && ++reads !== 2) return rows(custom)
    if (command === 'save_model_temperatures') ++saves
    throw new Error('busy')
  })
  await page.loadSettings()
  for (const invalid of ['', NaN, 2.01, -1]) {
    page.modelSettings.value.temperature_task2 = invalid
    await page.saveModelSettings()
  }
  assert.equal(saves, 0)
  page.modelSettings.value.temperature_task2 = 1
  await page.saveModelSettings()
  assert.equal(page.modelSettings.value, null)
  await page.saveModelSettings()
  assert.equal(saves, 1)
  await page.loadSettings()
  assert.deepEqual(page.modelSettings.value, custom)
})

test('presets keep saved custom values and reset batches temperature keys independently of other settings', async () => {
  const writes = []
  const page = harness(async (command, args) => {
    if (command === 'list_settings') return rows({ ...custom, other: 1 })
    writes.push([command, args.cmd])
    return true
  })
  await page.loadSettings()
  page.modelSettings.value.temperature_task1 = ''
  page.modelSettings.value.temperature_mode = 'balanced'
  await page.saveModelSettings()
  await page.settings.reset()
  await page.settings.update({ temperature_task1: '0.5' })
  assert.deepEqual(writes, [
    ['save_model_temperatures', { ...custom, temperature_mode: 'balanced' }],
    ['save_model_temperatures', { temperature_mode: null, temperature_task1: null, temperature_task2: null }],
    ['upsert_setting', { namespace: 'app', key: 'other', value: null }],
    ['upsert_setting', { namespace: 'app', key: 'temperature_task1', value: '0.5' }]
  ])
})
