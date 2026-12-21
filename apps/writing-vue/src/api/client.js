/**
 * Product API facade — Tauri only.
 * Electron / Fastify / file:// paths removed.
 */

import {
  listHistory,
  getHistoryDetail,
  getWritingHistoryStatistics,
  exportHistory,
  deleteHistoryAttempts,
  clearHistory
} from '@/api/history-repository.js'
import {
  saveDraft,
  submitAttempt,
  cloneWritingDraft,
  startEvaluation,
  listEvaluationEvents,
  cancelEvaluation,
  getEvaluationForAttempt,
  newIdempotencyKey
} from '@/api/writing-repository.js'
import {
  listSettings,
  upsertSetting,
  saveModelTemperatures,
  listAiConfigs,
  upsertAiConfig,
  deleteAiConfig,
  setDefaultAiConfig,
  testAiProvider
} from '@/api/settings-repository.js'
import { writingTopicsRepository } from '@/api/topics-repository.js'
import { isTauriRuntime } from '@/api/tauri-bridge.js'
import { adaptWritingHistoryDetail } from '@/utils/evaluation-result.js'
import { requireWritingAttemptMode } from '@/api/writing-mode.js'

const ERROR_MESSAGES = {
  invalid_api_key: 'API 密钥无效，请前往设置页面检查配置',
  insufficient_quota: 'API 余额不足，请充值后重试',
  rate_limit_exceeded: '请求频率超限，请稍后重试',
  rate_limited: '请求频率超限，请稍后重试',
  model_not_found: '模型不存在，请检查模型名称配置',
  timeout: '请求超时，请检查网络连接或稍后重试',
  network_error: '网络连接失败，请检查网络设置',
  server_error: '服务异常，请稍后重试',
  invalid_response_format: '评分数据解析失败，请点击"重试"按钮',
  start_failed: '启动评测失败，请重试',
  'ai.not_configured': '未配置 AI：请先在设置中添加并启用默认模型与 API Key。',
  'ai.subscription.needs_relogin': '订阅需要重新登录。可以在设置中改用 API Key。',
  'ai.subscription.quota_exhausted': '订阅额度已用完。可以在设置中改用 API Key。',
  'ai.subscription.login_failed': '订阅登录失败。可以在设置中改用 API Key。',
  'ai.subscription.backend_rejected': '订阅后端拒绝了请求。可以在设置中改用 API Key。',
  'ai.subscription.refresh_failed': '暂时无法刷新订阅登录。稍后会自动重试，也可以在 设置 → API 配置 中改用 API Key。',
  tauri_required: '需要 Tauri 运行时（Electron/Fastify 已移除）',
  unknown_error: '未知错误，请重试'
}

const evaluationListeners = new Map()
let listenerSequence = 0
const activePolls = new Map()

export function getErrorMessage(code, fallbackMessage = '') {
  const mapped = ERROR_MESSAGES[code]
  if (mapped) return mapped
  const message = typeof fallbackMessage === 'string' ? fallbackMessage.trim() : ''
  if (message) return message
  return ERROR_MESSAGES.unknown_error
}

/** Prefer backend Chinese message (e.g. startEvaluation) over bare error code. */
export function resolveApiErrorMessage(error, fallbackCode = 'unknown_error') {
  const code = error?.code || fallbackCode
  // Known product codes win over sparse/technical messages so UI stays consistent.
  if (code && ERROR_MESSAGES[code] && (code === 'ai.not_configured' || !String(error?.message || '').trim())) {
    return ERROR_MESSAGES[code]
  }
  const message = typeof error?.message === 'string' ? error.message.trim() : ''
  if (message) return message
  return getErrorMessage(code)
}

export function isAPIAvailable() {
  return isTauriRuntime()
}

function newId(prefix = 'id') {
  return `${prefix}-${Date.now()}-${Math.random().toString(36).slice(2, 10)}`
}

function normalizeAiConfig(item) {
  return {
    id: item.id,
    config_name: item.configName,
    provider: item.provider,
    protocol: item.protocol ?? 'chat',
    credential: item.credential ?? { kind: 'api_key' },
    base_url: item.baseUrl,
    default_model: item.defaultModel,
    is_default: !!item.isDefault,
    is_enabled: !!item.isEnabled,
    has_secret: !!item.hasSecret
  }
}

function toAiConfigCommand(data, id = null) {
  const cmd = {
    configName: data.config_name,
    provider: data.provider,
    protocol: data.protocol ?? 'chat',
    credential: data.credential ?? { kind: 'api_key' },
    baseUrl: data.base_url,
    defaultModel: data.default_model,
    isEnabled: data.is_enabled ?? data.enabled ?? true
  }
  if (id) cmd.id = id
  if (data.api_key) cmd.apiKey = data.api_key
  return cmd
}

export const configs = {
  async list() {
    return (await listAiConfigs()).map(normalizeAiConfig)
  },

  async getDefault() {
    const list = await this.list()
    return list.find((item) => item.is_default) || null
  },

  async create(data) {
    const created = normalizeAiConfig(await upsertAiConfig(toAiConfigCommand(data)))
    if (data.is_default) await setDefaultAiConfig(created.id)
    return created
  },

  async update(id, updates) {
    const all = await this.list()
    const prev = all.find((item) => item.id === id)
    if (!prev) {
      const err = new Error(`config not found: ${id}`)
      err.code = 'not_found'
      throw err
    }
    const next = { ...prev, ...updates, id }
    const updated = normalizeAiConfig(await upsertAiConfig(toAiConfigCommand(next, id)))
    if (updates.is_default) await setDefaultAiConfig(id)
    return updated
  },

  async delete(id) {
    return deleteAiConfig(id)
  },

  async setDefault(id) {
    return setDefaultAiConfig(id)
  },

  async toggleEnabled(id) {
    const all = await this.list()
    const prev = all.find((item) => item.id === id)
    if (!prev) {
      const err = new Error(`config not found: ${id}`)
      err.code = 'not_found'
      throw err
    }
    return this.update(id, { is_enabled: !prev.is_enabled })
  },

  async test(id) {
    const configId = String(id || '').trim()
    if (!configId) {
      throw new Error('请选择要测试的 API 配置')
    }
    return testAiProvider(configId)
  }
}

function emitEvaluationEvent(event) {
  evaluationListeners.forEach((listener) => {
    try {
      listener(event)
    } catch (error) {
      console.warn('写作评测事件监听器执行失败:', error)
    }
  })
}

function mapEventToUi(raw) {
  const eventType = String(raw.eventType || 'log').toLowerCase()
  const payload = raw.payload || {}
  const typeMap = {
    stage: 'stage',
    completed: 'complete',
    complete: 'complete',
    error: 'error',
    failed: 'error',
    log: 'log'
  }
  const type = typeMap[eventType] || eventType
  const data =
    typeof payload === 'object' && payload !== null
      ? { ...payload }
      : { message: String(payload || '') }
  if (raw.stage && !data.stage) {
    data.stage = raw.stage
    data.key = typeof raw.stage === 'string' ? raw.stage.toLowerCase() : raw.stage
  }
  return {
    type,
    sessionId: raw.sessionId,
    evaluationId: raw.evaluationId,
    sequence: raw.sequence,
    createdAt: raw.createdAt,
    data
  }
}

function pollEvaluationEvents(attemptId, evaluationId, afterSequence = 0) {
  if (!evaluationId || activePolls.has(evaluationId)) return
  let after = afterSequence
  let stopped = false
  const stop = () => {
    stopped = true
    activePolls.delete(evaluationId)
  }
  activePolls.set(evaluationId, stop)

  const tick = async () => {
    if (stopped) return
    try {
      const events = await listEvaluationEvents(evaluationId, after)
      if (stopped) return
      for (const raw of events || []) {
        if (raw.evaluationId && raw.evaluationId !== evaluationId) continue
        after = Math.max(after, Number(raw.sequence || 0))
        const event = mapEventToUi({ evaluationId, ...raw, sessionId: attemptId })
        emitEvaluationEvent(event)
        if (['complete', 'error', 'cancelled', 'interrupted'].includes(event.type)) {
          stop()
          return
        }
      }
      // The attempt returns its latest evaluation, which may be a new retry.
      const { evaluation } = await getEvaluationForAttempt(attemptId)
      if (stopped) return
      if (evaluation?.id && evaluation.id !== evaluationId) {
        stop()
        return
      }
      const terminal = mapEvaluationTerminal(evaluation, attemptId)
      if (terminal) {
        emitEvaluationEvent(terminal)
        stop()
      }
    } catch (err) {
      console.warn('poll evaluation events failed', err)
    }
    if (!stopped) setTimeout(tick, 1000)
  }
  void tick()
}

function mapEvaluationTerminal(evaluation, sessionId) {
  if (!evaluation?.id) return null
  const types = { completed: 'complete', degraded: 'complete', failed: 'error', interrupted: 'interrupted', cancelled: 'cancelled' }
  const type = types[String(evaluation.status || '').toLowerCase()]
  if (!type) return null
  return {
    type,
    sessionId,
    evaluationId: evaluation.id,
    data: type === 'error' ? (evaluation.error || {}) : { evaluation }
  }
}

async function startSubmittedEvaluation(payload) {
  const attemptId = payload.sessionId || payload.attemptId
  if (!attemptId) throw new Error('missing writing attempt id')
  const { handle } = await startEvaluation({
    attemptId,
    taskType: payload.taskType || payload.task_type || null,
    idempotencyKey: payload.idempotencyKey || newIdempotencyKey('eval'),
    retryOf: payload.retryOf || null,
    onEvent: (event) => emitEvaluationEvent(mapEventToUi({ ...event, sessionId: attemptId }))
  })
  const evaluationId = handle?.evaluationId || null
  pollEvaluationEvents(attemptId, evaluationId)
  return { sessionId: attemptId, evaluationId, handle }
}

export const evaluate = {
  async start(payload) {
    const attemptId = payload.sessionId || payload.attemptId || newId('attempt')
    const content = payload.content || payload.contentText || ''
    const mode = requireWritingAttemptMode(payload.mode)
    const promptSnapshot =
      payload.topic_text || payload.topicText || payload.promptSnapshot || null
    const taskType = payload.task_type || payload.taskType || null

    await saveDraft({
      attemptId,
      mode,
      assetId:
        payload.topic_id != null
          ? String(payload.topic_id)
          : payload.assetId || null,
      contentText: content,
      promptSnapshot,
      chartFacts: payload.chart_facts ?? payload.chartFacts ?? null,
      taskType,
      useCurrentCatalogChart: payload.useCurrentCatalogChart,
      durationMs: payload.durationMs,
      idempotencyKey: newIdempotencyKey('draft')
    })
    await submitAttempt(attemptId, newIdempotencyKey('submit'), payload.expectedCatalogChart)
    try {
      return await startSubmittedEvaluation({
        attemptId,
        taskType,
        retryOf: payload.retryOf || null
      })
    } catch (error) {
      // Persistence is the source of truth: surface the failure with the
      // submitted attempt id so the UI can offer a visible retry path.
      error.attemptId = attemptId
      throw error
    }
  },

  async cancel(sessionId) {
    const { evaluation } = await getEvaluationForAttempt(sessionId)
    const evaluationId = evaluation?.id
    if (!evaluationId) {
      return { cancelled: false, sessionId }
    }
    const cancelled = await cancelEvaluation(evaluationId)
    if (cancelled) activePolls.get(evaluationId)?.()
    return { cancelled: Boolean(cancelled), sessionId, evaluationId }
  },

  async cloneDraft(sessionId) {
    const { draft } = await cloneWritingDraft(sessionId, newIdempotencyKey('clone'))
    if (!draft?.attemptId && !draft?.attempt_id) {
      throw new Error('未能创建可编辑的写作副本')
    }
    return draft
  },

  // Retry an already-submitted attempt. Never save/submit again: Rust owns
  // the monotonic attempt state and rejects late draft mutations.
  async retry(payload) {
    return startSubmittedEvaluation(payload)
  },

  async getSessionState(sessionId) {
    const { evaluation } = await getEvaluationForAttempt(sessionId)
    let events = []
    if (evaluation?.id) {
      try {
        const rawEvents = await listEvaluationEvents(evaluation.id, 0)
        events = (rawEvents || []).map((raw) => mapEventToUi({ evaluationId: evaluation.id, ...raw, sessionId }))
      } catch (err) {
        console.warn('read evaluation events failed', err)
      }
      const terminal = mapEvaluationTerminal(evaluation, sessionId)
      if (terminal) {
        events.push(terminal)
      } else {
        const afterSequence = events.reduce((latest, event) => event.evaluationId === evaluation.id
          ? Math.max(latest, Number(event.sequence || 0))
          : latest, 0)
        pollEvaluationEvents(sessionId, evaluation.id, afterSequence)
      }
    }
    return {
      sessionId,
      evaluation,
      evaluationId: evaluation?.id || null,
      events,
      status: evaluation?.status || 'unknown'
    }
  },

  onEvent(callback) {
    if (typeof callback !== 'function') return null
    listenerSequence += 1
    const listenerId = `writing_eval_listener_${listenerSequence}`
    evaluationListeners.set(listenerId, callback)
    return listenerId
  },

  removeEventListener(listenerId) {
    if (!listenerId) return
    evaluationListeners.delete(listenerId)
  }
}

export const topics = writingTopicsRepository

function mapHistoryItemToEssay(item) {
  return {
    id: item.id,
    task_type: item.taskType ?? null,
    topic_title: item.title || 'Untitled',
    content: item.contentText || '',
    total_score: item.scoreValue ?? 0,
    submitted_at: item.submittedAt || '',
    duration: item.duration ?? Math.round((item.durationMs || 0) / 1000),
    status: item.status,
    source: 'tauri'
  }
}

export const essays = {
  async list(filters = {}, pagination = { page: 1, limit: 20 }) {
    const page = Number(pagination.page || 1)
    const limit = Number(pagination.limit || 20)
    const offset = (page - 1) * limit
    const result = await listHistory({
      activity: 'writing',
      limit,
      offset,
      search: filters.search || null,
      startDate: filters.startDate || filters.start_date || null,
      endDate: filters.endDate || filters.end_date || null,
      minScore: filters.minScore ?? filters.min_score ?? null,
      maxScore: filters.maxScore ?? filters.max_score ?? null,
      taskType: filters.taskType ?? filters.task_type ?? null
    })
    return {
      data: (result.items || []).map(mapHistoryItemToEssay),
      total: result.total,
      page,
      limit
    }
  },

  async getById(id) {
    const { detail } = await getHistoryDetail(id)
    if (!detail) return null
    // Shared V4 → UI adapter used by Result + History
    const adapted = adaptWritingHistoryDetail(detail)
    if (!adapted) return null
    return {
      ...adapted,
      id: adapted.id || id,
      source: 'tauri'
    }
  },

  async batchDelete(ids) {
    return { deleted: await deleteHistoryAttempts(ids) }
  },

  async deleteAll(activity, expectedCount, expectedVersion) {
    return { deleted: await clearHistory(activity, expectedCount, expectedVersion) }
  },

  async getStatistics(range = 'all') {
    const { statistics } = await getWritingHistoryStatistics(range)
    return statistics || { count: 0, latest: null, average: null }
  },

  async exportCSV(filters = {}) {
    const { result } = await exportHistory('csv', { activity: 'writing', ...filters })
    // Always return the CSV text body — callers historically did String(result)
    // which becomes "[object Object]" when given the full ExportHistoryResult.
    if (typeof result === 'string') return result
    return result?.body ?? ''
  }
}

const temperatureKeys = new Set(['temperature_mode', 'temperature_task1', 'temperature_task2'])

export const settings = {
  async getAll() {
    const { items } = await listSettings('app')
    const out = {}
    for (const item of items || []) {
      const key = item.key
      let value = item.value
      if (typeof value === 'string') {
        try {
          value = JSON.parse(value)
        } catch {
          // keep string
        }
      }
      out[key] = value
    }
    return out
  },

  async get(key) {
    const all = await this.getAll()
    return all[key]
  },

  async update(updates) {
    const entries = Object.entries(updates || {})
    const temperatures = entries.filter(([key]) => temperatureKeys.has(key))
    const grouped = temperatures.length > 1
    if (grouped) await saveModelTemperatures(Object.fromEntries(temperatures))
    for (const [key, value] of entries) {
      if (grouped && temperatureKeys.has(key)) continue
      await upsertSetting('app', key, value)
    }
    return true
  },

  async reset() {
    const all = await this.getAll()
    return this.update(Object.fromEntries(Object.keys(all).map(key => [key, null])))
  }
}

export default {
  configs,
  evaluate,
  topics,
  essays,
  settings,
  getErrorMessage,
  resolveApiErrorMessage,
  isAPIAvailable
}
