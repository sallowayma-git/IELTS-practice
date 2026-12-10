import { t } from '../i18n/index.js'
import { invokeCommand, unwrapCommandResponse } from './tauri-bridge.js'

export async function previewZyzReadingImport(payloadText) {
  const response = await invokeCommand('reading_preview_zyz_import', { cmd: { payloadText } })
  return unwrapCommandResponse(response, t('reading.preview-zyz-reading-records'))
}

export async function commitZyzReadingImport(payloadText, planId) {
  const response = await invokeCommand('reading_commit_zyz_import', { cmd: { payloadText, planId } })
  return unwrapCommandResponse(response, t('reading.import-zyz-reading-records'))
}
