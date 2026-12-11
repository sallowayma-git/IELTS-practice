/**
 * Annotations / dictionary / vocab / coach repository — Tauri only.
 */

import { invokeCommand, isTauriRuntime, unwrapCommandResponse } from '@/api/tauri-bridge.js'

export async function upsertAnnotation(cmd) {
  const response = await invokeCommand('annotation_upsert', { cmd })
  return { source: 'tauri', annotation: unwrapCommandResponse(response, 'annotation_upsert') }
}

export async function listAnnotations(assetId, attemptId = null) {
  const response = await invokeCommand('annotation_list', { assetId, attemptId })
  return { source: 'tauri', items: unwrapCommandResponse(response, 'annotation_list') || [] }
}

export async function deleteAnnotation(id, assetId, attemptId = null) {
  const response = await invokeCommand('annotation_delete', { id, assetId, attemptId })
  return !!unwrapCommandResponse(response, 'annotation_delete')
}

export async function revalidateAnnotations(assetId, attemptId, scope, document) {
  const response = await invokeCommand('annotation_revalidate', { assetId, attemptId, scope, document })
  return { source: 'tauri', items: unwrapCommandResponse(response, 'annotation_revalidate') || [] }
}

export async function lookupDictionary(term) {
  const response = await invokeCommand('dictionary_lookup', { term })
  return { source: 'tauri', entry: unwrapCommandResponse(response, 'dictionary_lookup') }
}

export async function upsertVocab(cmd) {
  const response = await invokeCommand('vocab_upsert', { cmd })
  return { source: 'tauri', item: unwrapCommandResponse(response, 'vocab_upsert') }
}

export async function listVocab(limit = 100, offset = 0) {
  const response = await invokeCommand('vocab_list', { limit, offset })
  return { source: 'tauri', items: unwrapCommandResponse(response, 'vocab_list') || [] }
}

export async function deleteVocab(id) {
  const response = await invokeCommand('vocab_delete', { id })
  return Boolean(unwrapCommandResponse(response, 'vocab_delete'))
}

export async function recordVocabAnswer(answer, { recognitionOnly } = {}) {
  const response = await invokeCommand('vocab_record_answer', { cmd: answer, recognitionOnly })
  const result = unwrapCommandResponse(response, 'vocab_record_answer')
  return { answerId: result.answerId, item: result.item ?? null }
}

export async function listVocabAnswers(itemId, listId = null, limit = 20) {
  const response = await invokeCommand('vocab_answer_history', { itemId, listId, limit })
  return unwrapCommandResponse(response, 'vocab_answer_history') || []
}

export async function ensureCoachThread(cmd) {
  const response = await invokeCommand('coach_ensure_thread', { cmd })
  return { source: 'tauri', thread: unwrapCommandResponse(response, 'coach_ensure_thread') }
}

export async function listCoachMessages(threadId, afterSequence = 0, limit = 100) {
  const response = await invokeCommand('coach_list_messages', {
    threadId,
    afterSequence,
    limit
  })
  return { source: 'tauri', items: unwrapCommandResponse(response, 'coach_list_messages') || [] }
}

export const enrichmentRepository = {
  upsertAnnotation,
  listAnnotations,
  deleteAnnotation,
  revalidateAnnotations,
  lookupDictionary,
  upsertVocab,
  listVocab,
  deleteVocab,
  recordVocabAnswer,
  listVocabAnswers,
  ensureCoachThread,
  listCoachMessages,
  isTauriRuntime
}

export default enrichmentRepository
