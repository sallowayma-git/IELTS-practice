import test from 'node:test'
import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'

const source = readFileSync(new URL('../../../apps/writing-vue/src/modules/settings/useDataTransfer.js', import.meta.url), 'utf8')
  .replace(/^import .*$/gm, '').replace(/^export /gm, '')

async function preview(report, failure) {
  const state = { calls: [], preferences: 0, changes: 0, refreshes: 0 }
  const deps = {
    document: {}, ref: value => ({ value }), t: key => key, formatUiError: String,
    pickBackupImportPath: async () => ({ grantId: 'grant' }),
    listBackups: async () => {
      state.refreshes++
      return { items: [{ grantId: 'fresh' }] }
    },
    useSettingsConfirm: () => config => { state.dialog = config },
    restoreAppearancePreferences: async (run, after) => {
      state.preferences++
      await after(await run())
    },
    importBackupPath: async (...args) => {
      state.calls.push(args)
      if (!args[1] && failure) throw failure
      return { report: args[1] ? report : args[2] ? { appended: { imported: 1 } } : { ok: true, unavailableReadingAssets: report.unavailableReadingAssets } }
    }
  }
  const transfer = new Function(...Object.keys(deps), source + '\nreturn useDataTransfer')(...Object.values(deps))
  state.model = transfer({ onRestored: () => state.changes++ })
  await state.model.importFromFile()
  assert.deepEqual(state.calls, [['grant', true]])
  return state
}

test('Atlas confirmation appends only the previewed plan without replacing preferences', async () => {
  const state = await preview({ atlasPlanId: 'token', counts: { ready: 1 } })
  assert.equal(state.dialog.danger, false)
  await state.dialog.onConfirm()
  assert.deepEqual(state.calls[1], ['grant', false, 'token'])
  assert.equal(state.preferences, 0)
  assert.equal(state.changes, 1)
})

test('nothing to append leaves the file untouched', async () => {
  const state = await preview({ atlasPlanId: 'token', counts: { ready: 0, duplicate: 1 } })
  assert.equal(state.dialog, undefined)
  assert.equal(state.model.message.value.type, 'info')
})

test('EVO restores still require the replacement keyword and reload preferences', async () => {
  const state = await preview({ ok: true, restorePlanId: 'reviewed' })
  assert.equal(state.dialog.keyword, 'settings.confirm-import')
  await state.dialog.onConfirm()
  assert.deepEqual(state.calls[1], ['grant', false, null, 'reviewed'])
  assert.equal(state.preferences, 1)
  assert.equal(state.changes, 1)
})

test('missing original passages are disclosed before and after replacement', async () => {
  const state = await preview({ ok: true, restorePlanId: 'reviewed', unavailableReadingAssets: ['missing'] })
  assert.match(state.dialog.message, /settings.missing-reading-versions/)
  await state.dialog.onConfirm()
  assert.match(state.model.message.value.text, /settings.missing-reading-versions/)
})

test('an invalid or unbound restore preview cannot open the confirmation', async () => {
  for (const report of [null, { ok: true }, { ok: false, restorePlanId: 'invalid' }]) {
    const state = await preview(report)
    assert.equal(state.dialog, undefined)
    assert.equal(state.model.message.value.type, 'error')
    assert.equal(state.preferences, 0)
  }
})

test('stale restore refreshes consumed grants and asks for another preview', async () => {
  const state = await preview({ ok: true, restorePlanId: 'stale' }, { code: 'backup.preview_changed' })
  await assert.rejects(state.dialog.onConfirm(), /settings.restore-preview-changed/)
  assert.equal(state.changes, 0)
  assert.equal(state.refreshes, 1)
  assert.equal(state.model.points.value[0].grantId, 'fresh')
})

test('oversized manual writes and imports explain their different recovery options', async () => {
  const tooLarge = async () => { throw { code: 'backup.too_large' } }
  const deps = {
    document: {}, ref: value => ({ value }), t: key => key, formatUiError: String,
    useSettingsConfirm: () => assert.fail, pickBackupImportPath: tooLarge,
    createBackup: tooLarge, createRestorePoint: tooLarge
  }
  const transfer = new Function(...Object.keys(deps), source + '\nreturn useDataTransfer')(...Object.values(deps))
  const model = transfer({ appVersion: () => 'test' })
  for (const run of [model.exportData, model.savePoint]) {
    await run()
    assert.equal(model.message.value.type, 'error')
    assert.match(model.message.value.text, /settings.large-backup-export/)
  }
  await model.importFromFile()
  assert.match(model.message.value.text, /settings.large-backup-import/)
})
