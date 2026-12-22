import { Channel } from '@tauri-apps/api/core'
import { invokeData } from './tauri-bridge.js'

// input and progress events: developer/docs/practice-sets.md
export function runExamImport(input, onProgress) {
  const onEvent = new Channel()
  onEvent.onmessage = onProgress
  return invokeData('exam_import_run', { input, onEvent })
}

export const cancelExamImport = (importId) =>
  invokeData('exam_import_cancel', { importId }, { allowNull: true })
