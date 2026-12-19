/**
 * Settings + backup + secret-ref client — Tauri only.
 */

import { invokeCommand, isTauriRuntime, unwrapCommandResponse } from '@/api/tauri-bridge.js'

export async function listSettings(namespace, keys) {
  const args = { namespace: namespace || null }
  if (keys !== undefined) args.keys = keys
  const response = await invokeCommand('list_settings', args)
  const items = unwrapCommandResponse(response, 'list_settings')
  if (keys !== undefined && !Array.isArray(items)) throw new Error('Invalid preference response')
  return { source: 'tauri', items: items || [] }
}

export async function upsertSetting(namespace, key, value) {
  const response = await invokeCommand('upsert_setting', {
    cmd: { namespace, key, value }
  })
  return { source: 'tauri', entry: unwrapCommandResponse(response, 'upsert_setting') }
}

export async function saveModelTemperatures(cmd) {
  const response = await invokeCommand('save_model_temperatures', { cmd })
  return unwrapCommandResponse(response, 'save_model_temperatures')
}

export async function setSecret(name, secret) {
  const response = await invokeCommand('set_secret', { cmd: { name, secret } })
  return unwrapCommandResponse(response, 'set_secret')
}

export async function listSecretRefs() {
  const response = await invokeCommand('list_secret_refs')
  return unwrapCommandResponse(response, 'list_secret_refs') || []
}

export async function listAiConfigs() {
  const response = await invokeCommand('ai_list_configs')
  return unwrapCommandResponse(response, 'ai_list_configs') || []
}

export async function upsertAiConfig(cmd) {
  const response = await invokeCommand('ai_upsert_config', { cmd })
  return unwrapCommandResponse(response, 'ai_upsert_config')
}

export async function deleteAiConfig(id) {
  const response = await invokeCommand('ai_delete_config', { id })
  return unwrapCommandResponse(response, 'ai_delete_config')
}

export async function setDefaultAiConfig(id) {
  const response = await invokeCommand('ai_set_default_config', { id })
  return unwrapCommandResponse(response, 'ai_set_default_config')
}

export async function testAiProvider(configId) {
  const response = await invokeCommand('ai_test_provider', { configId })
  return unwrapCommandResponse(response, 'ai_test_provider')
}

async function subscriptionCommand(command, args) {
  return unwrapCommandResponse(await invokeCommand(command, args), command)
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
  const response = await invokeCommand('create_backup', { appVersion: appVersion || null })
  const { manifest, path } = unwrapCommandResponse(response, 'create_backup')
  return { source: 'tauri', manifest, path }
}

export async function createRestorePoint() {
  unwrapCommandResponse(await invokeCommand('create_restore_point'), 'create_restore_point')
}

export async function listBackups() {
  const response = await invokeCommand('list_backups')
  return { source: 'tauri', items: unwrapCommandResponse(response, 'list_backups') || [] }
}

export async function pickBackupImportPath() {
  const response = await invokeCommand('pick_backup_import_path')
  return unwrapCommandResponse(response, 'pick_backup_import_path') || null
}

export async function importBackupPath(grantId, dryRun = true, atlasPlanId = null, restorePlanId = null) {
  const response = await invokeCommand('import_backup_path', { grantId, dryRun, atlasPlanId, restorePlanId })
  return { source: 'tauri', report: unwrapCommandResponse(response, 'import_backup_path') }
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
  const response = await invokeCommand('backup_status_get')
  return unwrapCommandResponse(response, 'backup_status_get')
}

/** Native folder picker (Rust side); cancel resolves with the unchanged status. */
export async function pickBackupMirrorDir() {
  const response = await invokeCommand('backup_mirror_dir_pick')
  return unwrapCommandResponse(response, 'backup_mirror_dir_pick')
}

/** The UI only uses `null`, which disables the mirror directory. */
export async function setBackupMirrorDir(path) {
  const response = await invokeCommand('backup_mirror_dir_set', { path })
  return unwrapCommandResponse(response, 'backup_mirror_dir_set')
}

export async function getStorageUsage() {
  return unwrapCommandResponse(await invokeCommand('storage_usage_get'), 'storage_usage_get')
}

export async function compactStorage() {
  return unwrapCommandResponse(await invokeCommand('storage_compact', { confirmed: true }), 'storage_compact')
}

export async function cleanStorage(scope) {
  return unwrapCommandResponse(await invokeCommand('storage_cleanup', { scope, confirmed: true }), 'storage_cleanup')
}
