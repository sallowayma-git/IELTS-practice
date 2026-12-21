import { t } from '../i18n/index.js'
/**
 * Listening attempt repository — Tauri only.
 *
 * Same conventions as reading-repository.js: literal command names, camelCase
 * invoke arguments and the `{ source: 'tauri', ... }` result envelope. The
 * listening view ships in a later stage; these wrappers are the only place
 * that may name the listening commands.
 */

import { convertFileSrc } from '@tauri-apps/api/core'
import { jiufen, isJiufenAsset } from '@/api/jiufen.js'
import { idictation, isIdictationListeningPreview } from '@/api/idictation.js'
import { invokeData, isTauriRuntime } from '@/api/tauri-bridge.js'

export function newKey(prefix = 'l') {
  return `${prefix}-${Date.now()}-${Math.random().toString(36).slice(2, 10)}`
}

/** Bare array of index entries (id, title, category, questionKinds, ...). */
export async function listListeningAssets() {
  const items = await invokeData('listening_list_assets')
  return { source: 'tauri', items: Array.isArray(items) ? items : [] }
}

export async function getListeningAssetPayload(assetId) {
  const normalizedAssetId = String(assetId || '').trim()
  if (!normalizedAssetId) {
    const error = new Error('listening_get_asset_payload: assetId is required')
    error.code = 'listening.asset_id_required'
    throw error
  }
  if (isJiufenAsset(normalizedAssetId)) return (await jiufen.payload(normalizedAssetId)).payload
  if (isIdictationListeningPreview(normalizedAssetId)) return idictation.listeningPayload(normalizedAssetId)

  return await invokeData('listening_get_asset_payload', {
    assetId: normalizedAssetId
  })
}

export async function getIndexedListeningAssetPayload(assetId) {
  return await invokeData('listening_get_asset_payload', { assetId, includeAsset: true })
}

/**
 * Audio never crosses IPC: the host's `ielts-audio` protocol resolves the
 * asset inside the pack root and streams it with range support, so the URL is
 * a plain string and failures surface on the <audio> element.
 */
export function getListeningAudioUrl(assetId) {
  const normalizedAssetId = String(assetId || '').trim()
  if (!normalizedAssetId) {
    const error = new Error('listening audio: assetId is required')
    error.code = 'listening.asset_id_required'
    throw error
  }
  return convertFileSrc(normalizedAssetId, 'ielts-audio')
}

export async function saveListeningDraft(payload) {
  if (isIdictationListeningPreview(payload.assetId)) throw new Error(t('listening.this-test-supports-temporary-answers-only'))
  return { source: 'tauri', attempt: await invokeData('listening_save_draft', {
    resumePosition: payload.resumePosition || null,
    cmd: {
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
  }) }
}

export async function getOpenListeningDraft(assetId) {
  if (isIdictationListeningPreview(assetId)) return { source: 'tauri', attempt: null }
  return {
    source: 'tauri',
    attempt: await invokeData('listening_get_open_draft', {
    assetId: String(assetId || '').trim()
  }) || null
  }
}

export async function submitListeningAttempt(payload) {
  if (isIdictationListeningPreview(payload.assetId)) throw new Error(t('listening.official-submission-is-unavailable-for-this'))
  if (isJiufenAsset(payload.assetId)) {
    return { source: 'tauri', result: await jiufen.submit('listening', payload) }
  }
  return {
    source: 'tauri',
    result: await invokeData('listening_submit_attempt', {
    cmd: {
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
  })
  }
}

export const listeningRepository = {
  listListeningAssets,
  getListeningAssetPayload,
  getListeningAudioUrl,
  saveListeningDraft,
  getOpenListeningDraft,
  submitListeningAttempt,
  newKey,
  isTauriRuntime
}

export default listeningRepository
