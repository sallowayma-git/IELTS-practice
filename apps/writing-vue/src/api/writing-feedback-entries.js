import { invokeCommand, unwrapCommandResponse } from '@/api/tauri-bridge.js'

export async function listWritingFeedbackEntries(attemptId) {
  const command = 'writing_feedback_entries_list'
  return unwrapCommandResponse(await invokeCommand(command, { attemptId }), command) || []
}

export async function saveWritingFeedbackEntry(cmd) {
  const command = 'writing_feedback_entry_save'
  return unwrapCommandResponse(await invokeCommand(command, { cmd }), command)
}

export async function deleteWritingFeedbackEntry(attemptId, entryId, expectedRevision) {
  const command = 'writing_feedback_entry_delete'
  return unwrapCommandResponse(await invokeCommand(command, { attemptId, entryId, expectedRevision }), command)
}
