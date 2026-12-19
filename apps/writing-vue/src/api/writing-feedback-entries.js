import { invokeData } from '@/api/tauri-bridge.js'

export async function listWritingFeedbackEntries(attemptId) {
  return await invokeData('writing_feedback_entries_list', { attemptId }) || []
}

export function saveWritingFeedbackEntry(cmd) {
  return invokeData('writing_feedback_entry_save', { cmd })
}

export function deleteWritingFeedbackEntry(attemptId, entryId, expectedRevision) {
  return invokeData('writing_feedback_entry_delete', { attemptId, entryId, expectedRevision })
}
