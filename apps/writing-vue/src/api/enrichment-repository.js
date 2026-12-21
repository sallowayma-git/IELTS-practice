/**
 * Annotations / dictionary / vocab / coach repository — Tauri only.
 */

import { invokeData, isTauriRuntime } from '@/api/tauri-bridge.js'

export async function upsertAnnotation(cmd) {
  return { source: 'tauri', annotation: await invokeData('annotation_upsert', { cmd }) }
}

export async function listAnnotations(assetId, attemptId = null) {
  return { source: 'tauri', items: await invokeData('annotation_list', { assetId, attemptId }) || [] }
}

export async function deleteAnnotation(id, assetId, attemptId = null) {
  return !!await invokeData('annotation_delete', { id, assetId, attemptId })
}

export async function revalidateAnnotations(assetId, attemptId, scope, document) {
  return { source: 'tauri', items: await invokeData('annotation_revalidate', { assetId, attemptId, scope, document }) || [] }
}

export async function lookupDictionary(term) {
  return { source: 'tauri', entry: await invokeData('dictionary_lookup', { term }) }
}

export async function upsertVocab(cmd) {
  return { source: 'tauri', item: await invokeData('vocab_upsert', { cmd }) }
}

export async function listVocab(limit = 100, offset = 0) {
  return { source: 'tauri', items: await invokeData('vocab_list', { limit, offset }) || [] }
}

export async function deleteVocab(id) {
  return Boolean(await invokeData('vocab_delete', { id }))
}

export async function recordVocabAnswer(answer, { recognitionOnly } = {}) {
  return await invokeData('vocab_record_answer', { cmd: answer, recognitionOnly })
}

export async function listVocabAnswers(itemId, limit = 20) {
  return await invokeData('vocab_answer_history', { itemId, limit }) || []
}

export async function ensureCoachThread(cmd) {
  return { source: 'tauri', thread: await invokeData('coach_ensure_thread', { cmd }) }
}

export async function listCoachMessages(threadId, afterSequence = 0, limit = 100) {
  return { source: 'tauri', items: await invokeData('coach_list_messages', {
    threadId,
    afterSequence,
    limit
  }) || [] }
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
