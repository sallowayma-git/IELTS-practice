/**
 * Writing evaluation client — Tauri persisted state machine only.
 */

import { Channel } from '@tauri-apps/api/core'
import { invokeData, isTauriRuntime } from '@/api/tauri-bridge.js'
import { requireWritingAttemptMode } from '@/api/writing-mode.js'

export function newIdempotencyKey(prefix = 'w') {
  return `${prefix}-${Date.now()}-${Math.random().toString(36).slice(2, 10)}`
}

export async function saveDraft(payload) {
  const taskType = String(payload.taskType ?? payload.task_type ?? '').trim().toLowerCase()
  if (taskType !== 'task1' && taskType !== 'task2') {
    throw new TypeError('writing task type must be task1 or task2')
  }
  const cmd = {
    attemptId: payload.attemptId,
    activity: 'writing',
    mode: requireWritingAttemptMode(payload.mode),
    assetId: payload.assetId || null,
    contentText: payload.contentText || '',
    promptSnapshot: payload.promptSnapshot || null,
    chartFacts: payload.chartFacts || null,
    taskType,
    durationMs: payload.durationMs ?? null,
    idempotencyKey: payload.idempotencyKey || newIdempotencyKey('draft')
  }
  const args = { cmd }
  if (payload.expectedDraft) args.expectedDraft = payload.expectedDraft
  if (taskType === 'task1' && cmd.mode === 'bank' && cmd.assetId && payload.useCurrentCatalogChart === true) {
    args.useCurrentCatalogChart = true
  }
  return { source: 'tauri', draft: await invokeData('writing_save_draft', args) }
}

export async function getDraft(attemptId) {
  return { source: 'tauri', draft: await invokeData('writing_get_draft', { attemptId }) }
}

export async function cloneWritingDraft(sourceAttemptId, idempotencyKey) {
  return {
    source: 'tauri',
    draft: await invokeData('writing_clone_draft', {
    cmd: {
      sourceAttemptId,
      idempotencyKey: idempotencyKey || newIdempotencyKey('clone')
    }
  })
  }
}

export async function submitAttempt(attemptId, idempotencyKey, expectedCatalogChart) {
  const args = {
    cmd: {
      attemptId,
      idempotencyKey: idempotencyKey || newIdempotencyKey('submit')
    }
  }
  if (expectedCatalogChart) args.expectedCatalogChart = expectedCatalogChart
  return { source: 'tauri', attempt: await invokeData('writing_submit_attempt', args) }
}

export async function startEvaluation(payload) {
  const onEvent = new Channel()
  onEvent.onmessage = (event) => {
    if (typeof payload.onEvent === 'function') payload.onEvent(event)
  }
  return {
    source: 'tauri',
    handle: await invokeData('writing_start_evaluation', {
    cmd: {
      attemptId: payload.attemptId,
      idempotencyKey: payload.idempotencyKey || newIdempotencyKey('eval'),
      taskType: payload.taskType || null,
      retryOf: payload.retryOf || null
    },
    onEvent
  })
  }
}

export async function listEvaluationEvents(evaluationId, afterSequence = 0) {
  return await invokeData('writing_list_evaluation_events', {
    evaluationId,
    afterSequence
  }) || []
}

export async function cancelEvaluation(evaluationId) {
  return !!await invokeData('writing_cancel_evaluation', { evaluationId })
}

export async function getEvaluationForAttempt(attemptId) {
  return {
    source: 'tauri',
    evaluation: await invokeData('writing_get_evaluation', { attemptId })
  }
}

export async function generateLexical(attemptId, { force = false } = {}) {
  return await invokeData('writing_generate_lexical', { attemptId, force })
}

export const writingRepository = {
  saveDraft,
  getDraft,
  cloneWritingDraft,
  submitAttempt,
  startEvaluation,
  listEvaluationEvents,
  cancelEvaluation,
  getEvaluationForAttempt,
  generateLexical,
  newIdempotencyKey,
  isTauriRuntime
}

export default writingRepository
