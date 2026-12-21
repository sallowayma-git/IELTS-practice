import { invokeData } from './tauri-bridge.js'

/**
 * One checklist action. Answers with the whole checklist, plus `createdId` or
 * `assetId` where the action makes one; `{ kind: 'range', from, to }`
 * answers with the tasks and practice sessions of up to 42 days.
 */
export async function checklistAction(action) {
  return await invokeData('checklist', { action })
}
