/**
 * Suite / endless / memorize mode repository — Tauri only.
 */

import { invokeData, isTauriRuntime } from '@/api/tauri-bridge.js'
import { endlessSubmitIdempotencyKey } from './mode-idempotency.js'

function newKey(prefix = 'mode') {
  return `${prefix}-${Date.now()}-${Math.random().toString(36).slice(2, 10)}`
}

export async function createSuite(payload) {
  return { source: 'tauri', session: await invokeData('suite_create', {
    cmd: {
      flowMode: payload.flowMode || 'simulation',
      frequencyScope: payload.frequencyScope || 'all',
      seed: payload.seed || null,
      sequence: (payload.sequence || []).map((item) =>
        typeof item === 'string'
          ? { assetId: item }
          : {
              assetId: item.assetId || item.examId || item.id,
              title: item.title || null,
              category: item.category || null
            }
      ),
      timer: payload.timer || null,
      idempotencyKey: payload.idempotencyKey || newKey('suite-create')
    }
  }) }
}

export async function getSuite(suiteId) {
  return { source: 'tauri', session: await invokeData('suite_get', { suiteId }) }
}

export async function submitSuitePassage(payload) {
  return { source: 'tauri', result: await invokeData('suite_submit_passage', {
    revisions: payload.revisions || null,
    cmd: {
      suiteId: payload.suiteId,
      assetId: payload.assetId,
      assetRevision: payload.assetRevision ?? null,
      assetFingerprint: payload.assetFingerprint || null,
      answers: payload.answers || {},
      markedQuestions: payload.markedQuestions || [],
      questionTimeline: payload.questionTimeline || [],
      durationMs: payload.durationMs ?? null,
      titleSnapshot: payload.titleSnapshot || null,
      timerSnapshot: payload.timerSnapshot || null,
      idempotencyKey: payload.idempotencyKey || newKey('suite-submit')
    }
  }) }
}

export async function cancelSuite(suiteId) {
  return { source: 'tauri', session: await invokeData('suite_cancel', { suiteId }) }
}

export async function createEndless(payload) {
  return { source: 'tauri', session: await invokeData('endless_create', {
    cmd: {
      poolPolicy: payload.poolPolicy || null,
      seed: payload.seed || null,
      idempotencyKey: payload.idempotencyKey || newKey('endless-create')
    }
  }) }
}

export async function getEndless(sessionId) {
  return { source: 'tauri', session: await invokeData('endless_get', { sessionId }) }
}

export async function listActiveEndless() {
  return await invokeData('endless_list_active')
}

export async function advanceEndless(sessionId) {
  return { source: 'tauri', session: await invokeData('endless_advance', {
    cmd: { sessionId }
  }) }
}

export async function saveEndlessPassageDraft(payload) {
  return { source: 'tauri', result: await invokeData('endless_save_passage_draft', {
    cmd: {
      sessionId: payload.sessionId,
      assetId: payload.assetId,
      assetRevision: payload.assetRevision ?? null,
      assetFingerprint: payload.assetFingerprint || null,
      answers: payload.answers || {},
      markedQuestions: payload.markedQuestions || [],
      questionTimeline: payload.questionTimeline || [],
      titleSnapshot: payload.titleSnapshot || null,
      timerSnapshot: payload.timerSnapshot || null,
      idempotencyKey: payload.idempotencyKey || `endless-draft-${payload.sessionId}-${payload.assetId}`
    }
  }) }
}

export async function saveSuitePassageDraft(payload) {
  return { source: 'tauri', result: await invokeData('suite_save_passage_draft', {
    cmd: {
      position: payload.position,
      suiteId: payload.suiteId,
      assetId: payload.assetId,
      assetRevision: payload.assetRevision ?? null,
      assetFingerprint: payload.assetFingerprint || null,
      answers: payload.answers || {},
      markedQuestions: payload.markedQuestions || [],
      questionTimeline: payload.questionTimeline || [],
      titleSnapshot: payload.titleSnapshot || null,
      timerSnapshot: payload.timerSnapshot || null,
      idempotencyKey: payload.idempotencyKey || `suite-draft-${payload.suiteId}-${payload.assetId}`
    }
  }) }
}

export async function cancelEndless(sessionId) {
  return { source: 'tauri', session: await invokeData('endless_cancel', { sessionId }) }
}

export async function submitEndless(payload) {
  const sessionId = String(payload.sessionId || '').trim()
  const assetId = String(payload.assetId || '').trim()
  return { source: 'tauri', result: await invokeData('endless_submit', {
    revisions: payload.revisions || null,
    cmd: {
      sessionId,
      assetId,
      assetRevision: payload.assetRevision ?? null,
      assetFingerprint: payload.assetFingerprint || null,
      answers: payload.answers || {},
      markedQuestions: payload.markedQuestions || [],
      questionTimeline: payload.questionTimeline || [],
      durationMs: payload.durationMs ?? null,
      titleSnapshot: payload.titleSnapshot || null,
      timerSnapshot: payload.timerSnapshot || null,
      // A lost IPC response is a retry of this exact session passage, not a
      // new submission. The server owns replay; this key must survive reload.
      idempotencyKey: payload.idempotencyKey || endlessSubmitIdempotencyKey(sessionId, assetId)
    }
  }) }
}

export async function createMemorize(payload) {
  return { source: 'tauri', session: await invokeData('memorize_create', {
    cmd: {
      assetId: payload.assetId,
      titleSnapshot: payload.titleSnapshot || null,
      idempotencyKey: payload.idempotencyKey || newKey('memorize')
    }
  }) }
}

export async function finishMemorize(attemptId) {
  return { source: 'tauri', attempt: await invokeData('memorize_finish', { attemptId }) }
}

export const modesRepository = {
  createSuite,
  getSuite,
  submitSuitePassage,
  saveSuitePassageDraft,
  cancelSuite,
  createEndless,
  getEndless,
  saveEndlessPassageDraft,
  cancelEndless,
  advanceEndless,
  submitEndless,
  createMemorize,
  finishMemorize,
  newKey,
  isTauriRuntime
}

export default modesRepository
