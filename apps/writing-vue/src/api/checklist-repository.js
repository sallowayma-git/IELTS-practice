import { invokeCommand, unwrapCommandResponse } from './tauri-bridge.js'

/**
 * One checklist action. Answers with the whole checklist, plus `createdId` or
 * `assetId` where the action makes one; `{ kind: 'day', day }` answers with that day.
 */
export async function checklistAction(action) {
  return unwrapCommandResponse(await invokeCommand('checklist', { action }), 'checklist')
}
