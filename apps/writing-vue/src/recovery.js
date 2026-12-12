import { invoke } from '@tauri-apps/api/core'
import { installContextMenuPolicy } from './utils/context-menu.js'
import './styles/recovery.css'

installContextMenuPolicy()

const byId = (id) => document.getElementById(id)
const buttons = [...document.querySelectorAll('button')]
const preview = byId('preview')
const status = byId('status')
const error = byId('error')
let verified = null

function clearPreview() {
  verified = null
  preview.hidden = true
}

function showError(message) {
  error.textContent = String(message)
  error.hidden = false
}

async function action(message, run, onError = () => {}) {
  error.hidden = true
  status.textContent = message
  for (const button of buttons) button.disabled = true
  try {
    await run()
  } catch (failure) {
    status.textContent = ''
    onError()
    showError(failure)
  } finally {
    for (const button of buttons) button.disabled = false
  }
}

byId('retry').onclick = () => action('正在重试…', async () => {
  await invoke('db_recovery_retry')
  status.textContent = '数据库已打开，正在重新启动…'
})

byId('open-directory').onclick = () => action('', () => invoke('db_recovery_open_directory'))

byId('verify-backup').onclick = () => action('选择备份后将自动验证。', async () => {
  const result = await invoke('db_recovery_verify_backup')
  if (result) {
    verified = result
    byId('backup-summary').textContent = result.fileName + ' · ' + result.attempts + ' 条练习记录'
    preview.hidden = false
    byId('preview-title').focus()
  }
  status.textContent = ''
}, clearPreview)

byId('restore').onclick = () => {
  if (!verified) return
  action('正在恢复备份…', async () => {
    await invoke('db_recovery_restore', { token: verified.token })
    clearPreview()
    status.textContent = '恢复完成，正在重新启动…'
  }, clearPreview)
}

invoke('db_recovery_status').then(({ detail, dataDir }) => {
  byId('detail').textContent = detail
  byId('data-directory').textContent = dataDir
}).catch(showError)
