/**
 * Reading attempt repository — Tauri only.
 */

import { jiufen, isJiufenAsset } from '@/api/jiufen.js'
import { idictation, isIdictationMaterial, isIdictationReading } from '@/api/idictation.js'
import { invokeData, isTauriRuntime } from '@/api/tauri-bridge.js'
import { normalizeReadingAssetList } from '@/api/reading-asset-list.js'

export function newKey(prefix = 'r') {
  return `${prefix}-${Date.now()}-${Math.random().toString(36).slice(2, 10)}`
}

/** `items` is always an array of entries with an id; see reading-asset-list.js. */
export async function listReadingAssets() {
  return {
    source: 'tauri',
    items: normalizeReadingAssetList(await invokeData('reading_list_assets'))
  }
}

export async function searchReadingLibrary(query) {
  return await invokeData('reading_search_library', { query })
}

export async function getReadingAssetPayload(assetId) {
  const normalizedAssetId = String(assetId || '').trim()
  if (!normalizedAssetId) {
    const error = new Error('reading_get_asset_payload: assetId is required')
    error.code = 'reading.asset_id_required'
    throw error
  }

  if (isJiufenAsset(normalizedAssetId)) return jiufen.payload(normalizedAssetId)
  if (isIdictationMaterial(normalizedAssetId)) return idictation.readerPayload(normalizedAssetId)

  return normalizeReadingAssetEnvelope(
    await invokeData('reading_get_asset_payload', {
    assetId: normalizedAssetId
  })
  )
}

export async function pickReadingPracticeAsset(category = null) {
  return await invokeData('reading_pick_practice_asset', {
    cmd: { category: category || null }
  })
}

/**
 * Bundled explanations ride inside the exam payload itself
 * (`payload.reviewExplanations`) — there is no separate explanation IPC.
 */
export async function getReadingPdfDataUrl(assetId) {
  const normalizedAssetId = String(assetId || '').trim()
  if (!normalizedAssetId) {
    throw new Error('reading_get_pdf_data_url: assetId is required')
  }
  return await invokeData('reading_get_pdf_data_url', {
    assetId: normalizedAssetId
  })
}

/**
 * Normalize the canonical `{ asset, payload }` DTO. One nested envelope is
 * accepted for old in-memory/cache entries created by the former adapter.
 */
export function normalizeReadingAssetEnvelope(value) {
  const candidate = value?.payload?.asset && Object.prototype.hasOwnProperty.call(value.payload, 'payload')
    ? value.payload
    : value
  if (candidate?.asset && Object.prototype.hasOwnProperty.call(candidate, 'payload')) {
    return { asset: candidate.asset, payload: candidate.payload }
  }
  return { asset: null, payload: candidate ?? null }
}

export async function saveReadingDraft(payload) {
  const cmd = {
      attemptId: payload.attemptId,
      assetId: payload.assetId,
      assetRevision: payload.assetRevision ?? null,
      assetFingerprint: payload.assetFingerprint || null,
      answers: payload.answers || {},
      markedQuestions: payload.markedQuestions || [],
      questionTimeline: payload.questionTimeline || [],
      titleSnapshot: payload.titleSnapshot || null,
      timerSnapshot: payload.timerSnapshot || null,
      idempotencyKey: payload.idempotencyKey || newKey('draft')
  }
  if (isIdictationReading(cmd.assetId)) return { source: 'tauri', attempt: await idictation.saveReading(cmd) }
  return { source: 'tauri', attempt: await invokeData('reading_save_draft', { cmd }) }
}

export async function getOpenReadingDraft(assetId, suiteId = null, endlessSessionId = null, attemptId = null) {
  const draft = await invokeData('reading_get_open_draft', {
    assetId: String(assetId || '').trim(),
    suiteId: String(suiteId || '').trim() || null,
    endlessSessionId: String(endlessSessionId || '').trim() || null,
    ...(attemptId ? { attemptId } : {})
  }) || null
  return {
    source: 'tauri',
    attempt: draft?.attempt || null,
    timelineState: draft?.timelineState,
    assetVersionUnavailable: draft?.assetVersionUnavailable === true,
    previousVersionAttempt: draft?.previousVersionAttempt || null,
    timer: draft?.timer || null
  }
}

export async function patchReadingAnswer(attemptId, questionId, answer, marked = false) {
  return !!await invokeData('reading_patch_answer', {
    attemptId,
    questionId,
    answer,
    marked
  })
}

export async function submitReadingAttempt(payload) {
  if (isJiufenAsset(payload.assetId)) {
    const { revisions, ...submission } = payload
    return { source: 'tauri', result: await jiufen.submit('reading', submission) }
  }
  const cmd = {
      attemptId: payload.attemptId,
      assetId: payload.assetId,
      assetRevision: payload.assetRevision ?? null,
      assetFingerprint: payload.assetFingerprint || null,
      answers: payload.answers || {},
      markedQuestions: payload.markedQuestions || [],
      questionTimeline: payload.questionTimeline || [],
      durationMs: payload.durationMs ?? null,
      titleSnapshot: payload.titleSnapshot || null,
      idempotencyKey: payload.idempotencyKey || newKey('submit')
  }
  if (isIdictationReading(cmd.assetId)) return { source: 'tauri', result: await idictation.submitReading(cmd) }
  return {
    source: 'tauri',
    result: await invokeData('reading_submit_attempt', { cmd, revisions: payload.revisions || null })
  }
}

export const readingRepository = {
  listReadingAssets,
  pickReadingPracticeAsset,
  getReadingAssetPayload,
  getReadingPdfDataUrl,
  normalizeReadingAssetEnvelope,
  saveReadingDraft,
  getOpenReadingDraft,
  patchReadingAnswer,
  submitReadingAttempt,
  newKey,
  isTauriRuntime
}

export default readingRepository
