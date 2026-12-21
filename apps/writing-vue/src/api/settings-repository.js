/**
 * Settings + backup + secret-ref client — Tauri only.
 */

import { invokeData, isTauriRuntime } from '@/api/tauri-bridge.js'

export async function listSettings(namespace, keys) {
  const args = { namespace: namespace || null }
  if (keys !== undefined) args.keys = keys
  const items = await invokeData('list_settings', args)
  if (keys !== undefined && !Array.isArray(items)) throw new Error('Invalid preference response')
  return { source: 'tauri', items: items || [] }
}

export async function upsertSetting(namespace, key, value) {
  return { source: 'tauri', entry: await invokeData('upsert_setting', {
    cmd: { namespace, key, value }
  }) }
}

export async function saveModelTemperatures(cmd) {
  return await invokeData('save_model_temperatures', { cmd })
}

export async function setSecret(name, secret) {
  return await invokeData('set_secret', { cmd: { name, secret } })
}

export async function listSecretRefs() {
  return await invokeData('list_secret_refs') || []
}

export async function listAiConfigs() {
  return await invokeData('ai_list_configs') || []
}

export async function upsertAiConfig(cmd) {
  return await invokeData('ai_upsert_config', { cmd })
}

export async function deleteAiConfig(id) {
  return await invokeData('ai_delete_config', { id })
}

export async function setDefaultAiConfig(id) {
  return await invokeData('ai_set_default_config', { id })
}

export async function testAiProvider(configId) {
  return await invokeData('ai_test_provider', { configId })
}

async function subscriptionCommand(command, args) {
  return await invokeData(command, args)
}

export const subscriptions = {
  listPlugins: () => subscriptionCommand('ai_sub_list_plugins'),
  beginLogin: (pluginId, method, riskConfirmed, accountId) =>
    subscriptionCommand('ai_sub_begin_login', { pluginId, method, riskConfirmed, accountId }),
  loginStatus: (ticket, openVerification = false) =>
    subscriptionCommand('ai_sub_login_status', { ticket, openVerification }),
  submitCallback: (ticket, url) => subscriptionCommand('ai_sub_submit_callback', { ticket, url }),
  cancelLogin: (ticket) => subscriptionCommand('ai_sub_cancel_login', { ticket }),
  listAccounts: () => subscriptionCommand('ai_sub_list_accounts'),
  removeAccount: (accountId) => subscriptionCommand('ai_sub_remove_account', { accountId }),
  listModels: (accountId, refresh) => subscriptionCommand('ai_sub_list_models', { accountId, refresh }),
  test: (accountId) => subscriptionCommand('ai_sub_test', { accountId })
}

export async function createBackup(appVersion) {
  const { manifest, path } = await invokeData('create_backup', { appVersion: appVersion || null })
  return { source: 'tauri', manifest, path }
}

export async function createRestorePoint() {
  await invokeData('create_restore_point')
}

export async function listBackups() {
  return { source: 'tauri', items: await invokeData('list_backups') || [] }
}

export async function pickBackupImportPath() {
  return await invokeData('pick_backup_import_path') || null
}

export async function importBackupPath(grantId, dryRun = true, atlasPlanId = null, restorePlanId = null) {
  return { source: 'tauri', report: await invokeData('import_backup_path', { grantId, dryRun, atlasPlanId, restorePlanId }) }
}

export const settingsRepository = {
  listSettings,
  upsertSetting,
  saveModelTemperatures,
  setSecret,
  listSecretRefs,
  listAiConfigs,
  upsertAiConfig,
  deleteAiConfig,
  setDefaultAiConfig,
  testAiProvider,
  createBackup,
  createRestorePoint,
  listBackups,
  pickBackupImportPath,
  importBackupPath,
  isTauriRuntime
}

export default settingsRepository

/** Data-safety status: integrity, read-only flag, snapshot dirs and latest snapshots. */
export async function getBackupStatus() {
  return await invokeData('backup_status_get')
}

/** Native folder picker (Rust side); cancel resolves with the unchanged status. */
export async function pickBackupMirrorDir() {
  return await invokeData('backup_mirror_dir_pick')
}

/** The UI only uses `null`, which disables the mirror directory. */
export async function setBackupMirrorDir(path) {
  return await invokeData('backup_mirror_dir_set', { path })
}

export async function getStorageUsage() {
  return await invokeData('storage_usage_get')
}

export async function compactStorage() {
  return await invokeData('storage_compact', { confirmed: true })
}

export async function cleanStorage(scope) {
  return await invokeData('storage_cleanup', { scope, confirmed: true })
}
