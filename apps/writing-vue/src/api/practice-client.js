/**
 * Practice surface — Tauri repositories only (Fastify removed).
 */

import { isJiufenAsset } from '@/api/jiufen.js'
import { isIdictationMaterial, isIdictationReading } from '@/api/idictation.js'
import {
  listReadingAssets,
  getReadingAssetPayload,
  saveReadingDraft,
  submitReadingAttempt,
  newKey as readingKey
} from '@/api/reading-repository.js'
import {
  createSuite,
  getSuite,
  submitSuitePassage,
  cancelSuite
} from '@/api/modes-repository.js'
import {
  getHistoryDetail,
  mapHistoryDetailToSubmission
} from '@/api/history-repository.js'
import {
  ensureCoachThread,
  listCoachMessages
} from '@/api/enrichment-repository.js'
import { Channel } from '@tauri-apps/api/core'
import { invokeCommand, unwrapCommandResponse } from '@/api/tauri-bridge.js'

function newKey(prefix = 'p') {
  return `${prefix}-${Date.now()}-${Math.random().toString(36).slice(2, 10)}`
}

export const practiceAssets = {
  async list(filters = {}, pagination = { page: 1, limit: 20 }) {
    const { items } = await listReadingAssets()
    let rows = items
    if (filters.activity && filters.activity !== 'reading') {
      rows = []
    }
    if (filters.search) {
      const q = String(filters.search).toLowerCase()
      rows = rows.filter((item) => String(item.title || item.id || '').toLowerCase().includes(q))
    }
    const page = Number(pagination.page || 1)
    const limit = Number(pagination.limit || 20)
    const offset = (page - 1) * limit
    return {
      data: rows.slice(offset, offset + limit),
      total: rows.length,
      page,
      limit
    }
  },

  async listAll(filters = {}) {
    const result = await this.list(filters, { page: 1, limit: 10000 })
    return result
  },

  async get(activity, assetId) {
    const normalizedAssetId = String(assetId || '').trim()
    if (isJiufenAsset(normalizedAssetId) || isIdictationMaterial(normalizedAssetId) || isIdictationReading(normalizedAssetId)) {
      const loaded = await getReadingAssetPayload(normalizedAssetId)
      return { ...loaded.asset, payload: loaded.payload }
    }
    const { items } = await listReadingAssets()
    const meta = items.find((item) => String(item.id) === normalizedAssetId) || null
    if (!meta) {
      const err = new Error(`asset not found: ${assetId}`)
      err.code = 'not_found'
      throw err
    }
    const loaded = await getReadingAssetPayload(normalizedAssetId)
    return {
      ...meta,
      ...(loaded.asset || {}),
      activity: activity || 'reading',
      payload: loaded.payload
    }
  }
}

export const practiceSessions = {
  async create(payload) {
    // Map legacy "create session + submit" to reading submit.
    const attemptId = payload.sessionId || payload.attemptId || newKey('reading')
    const result = await submitReadingAttempt({
      attemptId,
      assetId: payload.assetId || payload.examId || payload.asset?.id,
      assetRevision: payload.assetRevision ?? payload.asset?.schemaVersion ?? null,
      assetFingerprint: payload.assetFingerprint || payload.asset?.fingerprint || null,
      answers: payload.answers || payload.attempt?.answers || {},
      markedQuestions: payload.markedQuestions || payload.attempt?.markedQuestions || [],
      questionTimeline: payload.questionTimeline || payload.attempt?.questionTimelineLite || [],
      durationMs: payload.durationMs ?? payload.attempt?.durationMs ?? null,
      titleSnapshot: payload.titleSnapshot || payload.title || null,
      idempotencyKey: payload.idempotencyKey || newKey('submit')
    })
    return result.result
  },

  async getState(activity, sessionId) {
    const { detail } = await getHistoryDetail(sessionId)
    if (!detail) {
      return { id: sessionId, activity, status: 'unknown' }
    }
    const submission = mapHistoryDetailToSubmission(detail)
    return {
      ...detail,
      id: sessionId,
      activity: activity || detail?.summary?.activity || 'reading',
      status: detail?.attempt?.status || detail?.summary?.status || 'completed',
      submission
    }
  },

  async cancel(activity, sessionId) {
    // No open cancel command for single reading; treat as no-op success.
    return { id: sessionId, activity, status: 'cancelled' }
  }
}

export const practiceReadingSuite = {
  async create(payload = {}) {
    const { session } = await createSuite(payload)
    return session
  },

  async get(sessionId) {
    const { session } = await getSuite(sessionId)
    return session
  },

  async submitPassage(sessionId, assetId, payload = {}) {
    const { result } = await submitSuitePassage({
      suiteId: sessionId,
      assetId,
      assetRevision: payload.assetRevision ?? payload.asset?.schemaVersion ?? null,
      assetFingerprint: payload.assetFingerprint || payload.asset?.fingerprint || null,
      answers: payload.answers || payload.attempt?.answers || {},
      markedQuestions: payload.markedQuestions || payload.attempt?.markedQuestions || [],
      questionTimeline: payload.questionTimeline || payload.attempt?.questionTimelineLite || [],
      durationMs: payload.durationMs ?? payload.attempt?.durationMs ?? null,
      titleSnapshot: payload.titleSnapshot || null,
      timerSnapshot: payload.timerSnapshot || null,
      idempotencyKey: payload.idempotencyKey || newKey('suite-submit')
    })
    return result
  },

  async cancel(sessionId) {
    const { session } = await cancelSuite(sessionId)
    return session
  }
}

/** Reading record archive (backup). Browsing/deleting/exporting live in the unified history page. */
export const practiceHistory = {
  async exportArchive(filters = { activity: 'reading' }) {
    const activity = String(filters.activity || 'reading').toLowerCase()
    if (activity !== 'reading') {
      const error = new Error('仅支持阅读练习归档导出')
      error.code = 'reading.archive_unsupported'
      throw error
    }
    const response = await invokeCommand('reading_export_archive')
    return unwrapCommandResponse(response, 'reading_export_archive')
  },

  async importArchive(activity, payload) {
    if (String(activity || 'reading').toLowerCase() !== 'reading') {
      const error = new Error('仅支持阅读练习归档导入')
      error.code = 'reading.archive_unsupported'
      throw error
    }
    const response = await invokeCommand('reading_import_archive', {
      value: payload
    })
    const raw = unwrapCommandResponse(response, 'reading_import_archive') || {}
    const result = {
      imported: Number(raw.imported ?? raw.importedCount ?? 0),
      failed: Number(raw.failed ?? raw.failedCount ?? 0),
      report: Array.isArray(raw.report) ? raw.report : [],
      attemptIds: raw.attemptIds || raw.attempt_ids || [],
      committed: raw.committed === true
    }
    if (!result.committed || result.failed > 0) {
      const message = result.report[0]?.message || '阅读记录导入未提交，原有数据未修改'
      const error = new Error(message)
      error.code = 'reading.archive_import_failed'
      error.importResult = result
      throw error
    }
    return {
      ...result,
      importedCount: result.imported,
      failedCount: result.failed,
      skippedCount: 0,
      errors: []
    }
  }
}

async function readCoachMessages(threadId) {
  const messages = []
  let afterSequence = 0
  const limit = 100
  for (let page = 0; page < 1000; page += 1) {
    const { items } = await listCoachMessages(threadId, afterSequence, limit)
    if (!Array.isArray(items)) throw new Error('coach messages response is invalid')
    if (!items.length) break
    for (const item of items) {
      const sequence = Number(item?.sequence)
      if (!Number.isSafeInteger(sequence) || sequence <= afterSequence) {
        throw new Error('coach messages cursor did not advance')
      }
      afterSequence = sequence
      messages.push(item)
    }
    if (items.length < limit) break
    if (page === 999) throw new Error('coach messages pagination limit exceeded')
  }
  return messages
}

export const practiceCoach = {
  async listMessages(activity, sessionId = null, payload = {}) {
    const { thread } = await ensureCoachThread({
      activity: activity || 'reading',
      attemptId: sessionId || payload?.attemptId || null,
      assetId: payload?.assetId || payload?.examId || null,
      kind: payload?.kind || 'practice'
    })
    const threadId = thread?.id
    if (!threadId) {
      const error = new Error('coach thread missing id')
      error.code = 'coach.error'
      throw error
    }
    return { threadId, messages: await readCoachMessages(threadId) }
  },

  async query(activity, payload, sessionId = null, options = {}) {
    const threadCmd = {
      activity: activity || 'reading',
      attemptId: sessionId || payload?.attemptId || null,
      assetId: payload?.assetId || payload?.examId || null,
      kind: payload?.kind || 'practice'
    }
    const { thread } = await ensureCoachThread(threadCmd)
    const threadId = thread?.id
    if (!threadId) {
      const err = new Error('coach thread missing id')
      err.code = 'coach.error'
      throw err
    }

    const userText = payload?.content || ''
    if (!String(userText).trim()) {
      const error = new Error('教练问题不能为空')
      error.code = 'coach.empty_question'
      throw error
    }

    const notify = (event, data = {}) => {
      if (typeof options.onEvent !== 'function') return
      options.onEvent({ event, data })
    }

    notify('start', { threadId })
    try {
      notify('generation_start', { threadId })
      const invokeArgs = {
        cmd: {
          threadId,
          content: String(userText).trim(),
          questionContext: {
            activity: activity || 'reading',
            sessionId: sessionId || null,
            assetId: payload?.assetId || payload?.examId || null,
            mode: payload?.mode || null,
            locale: payload?.locale || 'zh',
            surface: payload?.surface || 'chat_widget',
            action: payload?.action || 'chat',
            promptKind: payload?.promptKind || 'freeform',
            selectedText: payload?.selectedText || '',
            selectedContext: payload?.selectedContext || null,
            focusQuestionNumbers: payload?.focusQuestionNumbers || [],
            focusQuestionIds: payload?.focusQuestionIds || [],
            attemptContext: payload?.attemptContext || null
          }
        }
      }
      if (typeof options.onDelta === 'function') {
        const onDelta = new Channel()
        onDelta.onmessage = (event) => {
          if (event?.event === 'delta') options.onDelta(String(event.data?.text ?? ''))
        }
        invokeArgs.onDelta = onDelta
      }
      const response = await invokeCommand('coach_run', invokeArgs)
      const result = unwrapCommandResponse(response, 'coach_run') || {}
      const answer = String(result.assistantMessage?.content || '').trim()
      if (!answer) {
        const error = new Error('教练未返回有效回答')
        error.code = 'invalid_response_format'
        throw error
      }
      const items = await readCoachMessages(threadId)
      notify('generation_complete', { threadId })
      notify('complete', { ...result, threadId, messages: items, answer })
      return { ...result, threadId, messages: items, answer, degraded: false }
    } catch (error) {
      notify('error', {
        threadId,
        code: error?.code || 'coach.error',
        message: error?.message || '教练请求失败'
      })
      throw error
    }
  },

  async forgetPreference(threadId, preferenceKey) {
    const response = await invokeCommand('coach_forget_preference', { threadId, preferenceKey })
    return unwrapCommandResponse(response, 'coach_forget_preference')
  }
}

export const practiceMigration = {
  async getStatus() {
    return {
      engine: 'tauri-sqlite-v2',
      fastify: false,
      electron: false
    }
  }
}

export default {
  assets: practiceAssets,
  sessions: practiceSessions,
  readingSuite: practiceReadingSuite,
  history: practiceHistory,
  coach: practiceCoach,
  migration: practiceMigration
}
