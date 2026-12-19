/**
 * Command table for the dev-only Tauri mock. Each handler receives the invoke
 * args and returns the bare `data` payload; tauri-mock.js wraps it in the
 * `{ ok: true, data }` envelope. Failures throw via `fail()` and come back as
 * `{ ok: false, error }`, the same shape the Rust CommandResponse uses.
 *
 * Command names are the ones registered in src-tauri/src/lib.rs. Anything the
 * UI calls that is not in this table is reported as `[dev-mock] unhandled`.
 */
import { createCompanionHandlers } from './companion-mock.js'
import { createChecklist } from './checklist.js'
import { createDayMoods } from './day-moods.js'
import { advance, createReviewQueue, restoredReview } from './memory.js'
import {
  APP_INFO,
  EVAL_EVENT_TEMPLATE,
  buildWritingEvaluation,
  writingDetail,
} from './seed.js'
import { coachScenarioMessages } from './coach-scenarios.js'
import { createDeviceSync } from './device-sync.js'
import { buildWritingReviewFixture } from './writing-review-fixtures.mjs'
import { mockWritingReviewFields } from './mock-writing-review.mjs'
import { weeklyReports } from './weekly-reports.js'
import { mockLocalReadingSuites, mockTimerElapsedMs } from './local-reading-suites.js'

const ZERO_MEMORY_CHANGES = { newCandidates: 0, promoted: 0, reinforced: 0, refined: 0, improved: 0, regressed: 0, contradicted: 0, superseded: 0 }

function fail(code, message, errorKind) {
  const error = new Error(message)
  error.envelope = { code, message, retryable: errorKind === 'temporary' }
  if (errorKind) error.envelope.context = { errorKind }
  return error
}

let mirrorDir = null

function backupStatus() {
  const at = new Date().toISOString()
  const snapshot = (name) => ({ path: `C:/atlas/backups/${name}`, createdAt: at })
  return {
    integrity: 'ok',
    integrityDetail: null,
    readOnly: false,
    backupsDir: 'C:/atlas/backups',
    mirrorDir,
    mirrorReachable: mirrorDir ? true : null,
    mirrorLatest: mirrorDir ? snapshot('mirror-daily.db') : null,
    latestAuto: snapshot('pre-daily.db'),
  }
}

/** Mark a handler payload as a bare command result (no CommandResponse envelope). */
function bare(payload) {
  return { __bareInvoke: true, payload }
}

// A Rust Result<T, String> rejects invoke with the string itself.
function rejectBare(message) {
  throw Object.assign(new Error(message), { __bareInvoke: true })
}

function writingChartFacts(value) {
  if (value == null) return null
  if (typeof value !== 'string' || Array.from(value).length > 2000) {
    throw fail('writing.validation', 'chart facts must contain at most 2000 characters')
  }
  return value.trim() || null
}

const clone = (value) => JSON.parse(JSON.stringify(value ?? null))
const idFrom = (prefix) => `${prefix}-${Date.now().toString(36)}-${Math.random().toString(36).slice(2, 8)}`

const SUBSCRIPTION_PLUGIN = {
  id: 'codex', display_name: 'ChatGPT（Codex 订阅）', protocol: 'responses',
  login_methods: ['browser', 'device_code'], experimental: true
}

function subscriptionFailure(code, message) {
  const error = fail("ai.subscription." + code, message + "。可以在 设置 → API 配置 中改用 API Key")
  error.envelope.context = { suggest_api_key: true }
  return error
}

function mockSubscriptionAccount(state, status = 'active') {
  const previous = state.subscriptions.accounts[0]
  if (previous) return previous
  const id = idFrom('sub')
  const account = {
    id, plugin_id: SUBSCRIPTION_PLUGIN.id, email: 'learner@example.test', plan: 'plus',
    status, quota_exhausted: state.subscriptions.scenario === 'quota_exhausted'
  }
  state.subscriptions.accounts.push(account)
  state.aiConfigs.push({
    id, configName: SUBSCRIPTION_PLUGIN.display_name, provider: SUBSCRIPTION_PLUGIN.id,
    protocol: 'responses', credential: { kind: 'subscription', pluginId: SUBSCRIPTION_PLUGIN.id, accountId: id },
    baseUrl: 'https://chatgpt.com/backend-api/codex', defaultModel: 'gpt-5.4',
    isDefault: false, isEnabled: true, hasSecret: true
  })
  return account
}

function mockLogin(store, ticket) {
  const login = ownOf(store.tickets, ticket)
  if (!login) throw subscriptionFailure('login_failed', '登录已失效，请重试')
  return login
}

const dateOf = (iso) => String(iso || '').slice(0, 10)

/** Lowercase trimmed comparison for reading answers; both sides are strings. */
const sameAnswer = (left, right) => String(left ?? '').trim().toLowerCase() === String(right ?? '').trim().toLowerCase()

// Ids come from invoke args, so bracket lookups must only ever see own keys:
// '__proto__'/'constructor' would otherwise resolve to Object.prototype members.
const hasOwn = (obj, key) => obj != null && Object.prototype.hasOwnProperty.call(obj, key)
const ownOf = (obj, key) => (hasOwn(obj, key) ? obj[key] : undefined)

/** String tokens of an answer value, mirroring scoring.rs split_answer_tokens. */
const answerTokens = (value) => (Array.isArray(value) ? value : [value])
  .map((item) => String(item ?? '').trim())
  .filter((token) => token !== '')

/** Mirrors scoring.rs resolve_match_mode: checkbox arrays are sets, other arrays alternatives. */
const matchModeOf = (correct, control) => {
  if (Array.isArray(correct)) return control === 'checkbox' ? 'set' : 'alternatives'
  return 'single'
}

// Mirrors crates/ielts-db/src/soul.rs validate_soul_field_at.
const SOUL_KEYS = new Set([
  'soul.nickname', 'soul.address', 'soul.tone', 'soul.toneSuggestion', 'soul.targetBand',
  'soul.examDate', 'soul.message', 'soul.companionNotes',
])

function tomorrowLocal() {
  const date = new Date()
  date.setDate(date.getDate() + 1)
  return `${date.getFullYear()}-${String(date.getMonth() + 1).padStart(2, '0')}-${String(date.getDate()).padStart(2, '0')}`
}

function validateSoulField(key, value) {
  if (!SOUL_KEYS.has(key)) throw fail('soul.invalid_field', `invalid Soul field: ${key}`)
  if (value == null) return
  const text = typeof value === 'string' ? value : ''
  let valid = false
  switch (key) {
    case 'soul.nickname': valid = typeof value === 'string' && [...text].length <= 40; break
    case 'soul.address': valid = text === '你' || text === '您'; break
    case 'soul.tone':
    case 'soul.toneSuggestion': valid = ['温和', '平衡', '直接'].includes(text); break
    case 'soul.targetBand': valid = typeof value === 'number' && Number.isFinite(value)
      && value >= 4 && value <= 9 && value * 2 === Math.round(value * 2); break
    case 'soul.examDate': valid = text === '' || /^\d{4}-\d{2}-\d{2}$/.test(text) && text >= tomorrowLocal(); break
    case 'soul.message':
    case 'soul.companionNotes': valid = typeof value === 'string' && [...text].length <= 1000; break
  }
  if (!valid) throw fail('soul.invalid_field', `invalid Soul field: ${key}`)
}

// ------------------------------------------------------------ history ----

function filterHistory(items, query = {}) {
  const search = String(query.search || '').trim().toLowerCase()
  return items.filter((item) => {
    if (item.mode === 'memorize') return false
    const activeSuite = item.status === 'active' && item.mode === 'suite' && item.id === item.suiteId
    if (!activeSuite && !['completed', 'failed', 'interrupted', 'cancelled'].includes(item.status)) return false
    if (query.activity && item.activity !== query.activity) return false
    if (query.taskType && item.taskType !== query.taskType) return false
    if (search && ![item.id, item.title, item.promptSnapshot, item.contentText].some(value => String(value || '').toLowerCase().includes(search))) return false
    const date = dateOf(item.submittedAt || item.startedAt)
    if (query.startDate && date < query.startDate) return false
    if (query.endDate && date > query.endDate) return false
    if ((query.minScore != null || query.maxScore != null)
      && (item.scoreValue == null || (query.scoreScale && item.scoreScale !== query.scoreScale))) return false
    if (query.minScore != null && Number(item.scoreValue) < Number(query.minScore)) return false
    if (query.maxScore != null && Number(item.scoreValue) > Number(query.maxScore)) return false
    return true
  })
}

function sortNewestFirst(items) {
  return [...items].sort((a, b) => String(b.submittedAt || b.startedAt).localeCompare(String(a.submittedAt || a.startedAt)) || String(b.id).localeCompare(String(a.id)))
}

function criteriaOf(detail) {
  return detail?.evaluation?.score || null
}

function writingStatistics(state) {
  const writing = sortNewestFirst(state.history.items.filter((item) => item.activity === 'writing'))
  const scored = writing
    .map((item) => ({ item, score: criteriaOf(state.history.details[item.id]) }))
    .filter((row) => row.score)
  const average = (key) => {
    if (!scored.length) return null
    const total = scored.reduce((sum, row) => sum + Number(row.score[key] || 0), 0)
    return Math.round((total / scored.length) * 10) / 10
  }
  const latest = scored[0]
  const pick = (score) => ({ taskResponse: score.taskResponse, coherence: score.coherence, lexical: score.lexical, grammar: score.grammar })
  return {
    count: writing.length,
    latest: latest
      ? { score: pick(latest.score), taskType: latest.item.taskType, submittedAt: latest.item.submittedAt }
      : null,
    average: scored.length
      ? { taskResponse: average('taskResponse'), coherence: average('coherence'), lexical: average('lexical'), grammar: average('grammar') }
      : null,
  }
}

function questionStatistics(state) {
  const labels = {
    form_completion: '表单填空', single_choice: '单选题', multi_choice: '多选题', matching: '匹配题',
    completion: '填空题', judgement: '判断题', tfng: '判断题（T/F/NG）',
    true_false_not_given: '判断题（T/F/NG）', yes_no_not_given: '判断题（Y/N/NG）',
    sentence_completion: '句子填空', summary_completion: '摘要填空',
    heading_match: '标题匹配', matching_headings: '标题匹配', matching_information: '信息匹配',
    unknown: '未映射题型'
  }
  const stats = new Map()
  for (const item of state.history.items) {
    if (!['reading', 'listening'].includes(item.activity) || item.status !== 'completed' || item.mode === 'memorize') continue
    const answers = item.mode === 'suite'
      ? Object.values(state.history.details).flatMap(({ attempt }) => attempt?.suiteId === item.id ? attempt.answers || [] : [])
      : state.history.details[item.id]?.attempt?.answers || []
    for (const answer of answers) {
      if (typeof answer.isCorrect !== 'boolean') continue
      const kind = answer.questionKind || 'unknown'
      const key = `${item.activity}:${kind}`
      const row = stats.get(key) || { activity: item.activity, kind, label: labels[kind] || kind, correct: 0, wrong: 0 }
      row[answer.isCorrect ? 'correct' : 'wrong'] += 1
      stats.set(key, row)
    }
  }
  return [...stats.values()]
}

function passageStatistics(state, filters = {}) {
  const categoryByAsset = new Map(
    (state.reading?.assets || []).map((asset) => [asset.id, String(asset.category || '').toUpperCase()])
  )
  const passages = new Map()
  for (const item of state.history.items) {
    if (item.activity !== 'reading' || item.status !== 'completed' || item.mode === 'memorize') continue
    if (filters.startDate && String(item.submittedAt || '').slice(0, 10) < filters.startDate) continue
    if (filters.endDate && String(item.submittedAt || '').slice(0, 10) > filters.endDate) continue
    const detail = state.history.details[item.id]
    const subAttempts = item.mode === 'suite'
      ? Object.values(state.history.details).map((d) => d?.attempt).filter((a) => a?.suiteId === item.id)
      : [detail?.attempt].filter(Boolean)
    for (const attempt of subAttempts) {
      const passage = categoryByAsset.get(attempt.assetId)
      if (!['P1', 'P2', 'P3'].includes(passage)) continue
      const bucket = passages.get(passage) || { kind: passage, correct: 0, n: 0, typesMap: new Map() }
      for (const answer of attempt.answers || []) {
        if (typeof answer.isCorrect !== 'boolean') continue
        const qKind = String(answer.questionKind || 'unknown')
        const typeRow = bucket.typesMap.get(qKind) || { kind: qKind, correct: 0, n: 0 }
        const ok = answer.isCorrect ? 1 : 0
        typeRow.correct += ok
        typeRow.n += 1
        bucket.typesMap.set(qKind, typeRow)
        bucket.correct += ok
        bucket.n += 1
      }
      passages.set(passage, bucket)
    }
  }
  return ['P1', 'P2', 'P3']
    .filter((key) => passages.has(key))
    .map((key) => {
      const { kind, correct, n, typesMap } = passages.get(key)
      const types = [...typesMap.values()].sort((a, b) => b.n - a.n || a.kind.localeCompare(b.kind))
      return { kind, correct, n, types }
    })
}

function canonicalRadarKind(rawKind, activity) {
  const tag = String(rawKind || 'unknown').trim().toLowerCase().replace(/[-\s]+/g, '_')
  if (tag === 'mcq' || tag === 'multiple_choice') return 'multi_choice'
  if (activity === 'listening') {
    if (tag === 'note_completion') return 'notes_completion'
    if (tag === 'diagram_label_completion') return 'diagram_completion'
    return tag
  }
  if (['tfng', 'yng', 'ynng', 'true_false_not_given', 'yes_no_not_given'].includes(tag)) return 'judgement'
  if (tag === 'matching_headings') return 'heading_match'
  if (tag === 'matching_information') return 'paragraph_match'
  if (['classification', 'matching_features', 'matching_sentence_endings'].includes(tag)) return 'matching'
  if (tag === 'short_answer' || tag.endsWith('_completion')) return 'completion'
  return tag
}

function radarStatistics(state, filters = {}) {
  const activityFilter = filters.activity
  const attempts = sortNewestFirst(
    state.history.items.filter((item) => {
      if (!['reading', 'listening'].includes(item.activity)) return false
      if (activityFilter && item.activity !== activityFilter) return false
      if (item.status !== 'completed' || item.mode === 'memorize') return false
      const day = String(item.submittedAt || '').slice(0, 10)
      if (filters.startDate && day < filters.startDate) return false
      if (filters.endDate && day > filters.endDate) return false
      return true
    })
  )
  const byKind = new Map()
  for (const item of attempts) {
    const answers = item.mode === 'suite'
      ? Object.values(state.history.details).flatMap(({ attempt }) => attempt?.suiteId === item.id ? attempt.answers || [] : [])
      : state.history.details[item.id]?.attempt?.answers || []
    const perAttempt = new Map()
    for (const answer of answers) {
      if (typeof answer.isCorrect !== 'boolean') continue
      const kind = canonicalRadarKind(answer.questionKind, item.activity)
      const cell = perAttempt.get(kind) || { correct: 0, n: 0 }
      cell.correct += answer.isCorrect ? 1 : 0
      cell.n += 1
      perAttempt.set(kind, cell)
    }
    for (const [kind, cell] of perAttempt) {
      const row = byKind.get(kind) || {
        kind,
        correct: 0,
        wrong: 0,
        attempts: 0,
        latestCorrect: cell.correct,
        latestCount: cell.n,
      }
      row.correct += cell.correct
      row.wrong += cell.n - cell.correct
      row.attempts += 1
      byKind.set(kind, row)
    }
  }
  return [...byKind.values()]
}

function historyExportBody(items, format) {
  if (format === 'json') return JSON.stringify(items)
  const score = item => (item.scoreDisplay || '—') + (item.scoreEstimate ? ' (offline estimate)' : '')
  if (format === 'markdown') {
    return ['# IELTS EVO History', ...items.map(item => `- ${item.title} · ${score(item)}`)].join('\n')
  }
  const cell = value => /[,"\r\n]/.test(value) ? `"${String(value).replace(/"/g, '""')}"` : value
  const rows = items.map(item => [
    item.id, item.activity, item.taskType, item.title, item.status, item.mode, item.submittedAt,
    item.durationMs, item.scoreValue, item.scoreScale, score(item)
  ].map(cell).join(','))
  return ['id,activity,task_type,title,status,mode,submitted_at,duration_ms,score_value,score_scale,score_display', ...rows].join('\n') + '\n'
}

function clearableIds(state, activity) {
  return state.history.items.filter((item) => item.mode !== 'memorize' && (!activity || item.activity === activity))
    .map(item => item.id).sort()
}

// ------------------------------------------------------------ reading ----

function readingDraftRecord(draft) {
  const marked = new Set(draft.markedQuestions || [])
  const questionIds = new Set([...Object.keys(draft.answers || {}), ...marked])
  return {
    schemaVersion: 1, id: draft.attemptId, assetId: draft.assetId, activity: 'reading',
    mode: draft.suiteId ? 'suite' : 'single', suiteId: draft.suiteId || null, status: 'draft', startedAt: draft.startedAt,
    titleSnapshot: draft.titleSnapshot,
    answers: [...questionIds].map(questionId => ({
      questionId, answer: ownOf(draft.answers, questionId) ?? null, marked: marked.has(questionId)
    }))
  }
}

function readingQuestionGroup(payload, questionId) {
  return payload?.questionGroups?.find(group => group.questionIds?.includes(questionId))
}

function readingQuestionControl(payload, questionId) {
  return ownOf(payload?.interactionModel, questionId)?.control
    || (readingQuestionGroup(payload, questionId)?.kind === 'multi_choice' ? 'checkbox' : undefined)
}

function readingQuestionWeight(payload, questionId) {
  return choiceQuestionWeight(ownOf(payload?.answerKey, questionId), readingQuestionControl(payload, questionId))
}

function recordReadingSubmission(state, cmd, suiteId = null) {
  const asset = state.reading.assets.find((entry) => entry.id === cmd.assetId)
  const payload = ownOf(state.reading.payloads, cmd.assetId)?.payload
  const key = payload?.answerKey || {}
  const questionIds = Object.keys(key)
  const answers = questionIds.map((questionId) => {
    const answer = ownOf(cmd.answers, questionId) ?? null
    const control = readingQuestionControl(payload, questionId)
    return {
      questionId,
      answer,
      isCorrect: choiceAnswerIsCorrect(answer, key[questionId], control),
      weight: readingQuestionWeight(payload, questionId),
      questionKind: readingQuestionGroup(payload, questionId)?.kind || null,
      marked: (cmd.markedQuestions || []).includes(questionId),
    }
  })
  const correctCount = answers.reduce((sum, row) => sum + (row.isCorrect ? row.weight : 0), 0)
  const questionCount = answers.reduce((sum, row) => sum + row.weight, 0) || 1
  const ratio = Math.round((correctCount / questionCount) * 100) / 100
  const attemptId = cmd.attemptId || idFrom('reading')
  const submittedAt = new Date().toISOString()
  const startedAt = new Date(Date.parse(submittedAt) - (cmd.durationMs ?? 0)).toISOString()
  const item = {
    id: attemptId,
    activity: 'reading',
    title: cmd.titleSnapshot || asset?.title || 'Reading practice',
    status: 'completed',
    mode: suiteId ? 'suite' : 'single',
    suiteId,
    submittedAt,
    durationMs: cmd.durationMs ?? 0,
    scoreValue: ratio,
    scoreScale: 'ratio',
    scoreLabel: 'Accuracy',
    scoreDisplay: `${Math.round(ratio * 100)}%`,
    taskType: 'reading',
    assetId: cmd.assetId,
    sessionId: `session-${attemptId}`,
  }
  if (!suiteId) state.history.items.unshift(item)
  // Same AttemptRecord shape as AttemptRecord in crates/ielts-domain/src/dto/attempt.rs.
  const attempt = {
    schemaVersion: 1,
    id: attemptId,
    activity: 'reading',
    mode: item.mode,
    suiteId,
    status: 'completed',
    startedAt,
    submittedAt,
    completedAt: submittedAt,
    durationMs: item.durationMs,
    scoreValue: ratio,
    scoreScale: 'ratio',
    correctCount,
    questionCount,
    assetId: cmd.assetId,
    titleSnapshot: item.title,
    answers,
    annotations: [],
  }
  state.history.details[attemptId] = { summary: item, attempt: clone(attempt), submittedAssetFingerprint: asset?.fingerprint || null }
  delete state.reading.drafts[attemptId]
  // Mirror the Tauri ReadingSubmitResult contract (attempt + score + comparisons)
  // so view-model mapping in useReadingAttempt behaves like production.
  return {
    attempt,
    score: { correct: correctCount, total: questionCount, accuracy: ratio, percentage: Math.round(ratio * 100) },
    comparisons: answers.map((row) => {
      const correctAnswer = ownOf(key, row.questionId) ?? null
      const control = readingQuestionControl(payload, row.questionId)
      return {
        questionId: row.questionId,
        userAnswer: row.answer,
        correctAnswer,
        matchMode: matchModeOf(correctAnswer, control),
        normalizedUser: answerTokens(row.answer),
        normalizedCorrect: answerTokens(correctAnswer),
        isCorrect: row.isCorrect,
        weight: row.weight,
        questionKind: row.questionKind,
      }
    }),
    idempotentReplay: false,
    // Known dev-mock gap: the real backend derives analysisSignals from the
    // scored attempt (analyze_reading_attempt); the mock ships none.
    analysisSignals: null,
  }
}

// ------------------------------------------------------------ writing ----

function emitEvaluation(state, host, evaluationId, attemptId, channel, taskType) {
  const events = state.writing.events[evaluationId] || []
  const attempt = ownOf(state.writing.attempts, attemptId)
  const draft = ownOf(state.writing.drafts, attemptId)
  const contentText = attempt?.contentText ?? draft?.contentText ?? ''
  const chartFacts = attempt ? attempt.chartFactsSnapshot : draft?.chartFacts
  const topic = state.topics.find(row => row.id === (attempt?.assetId ?? draft?.assetId))
  const finish = () => {
    const band = taskType === 'task1' ? 6.0 : 6.5
    const evaluation = buildWritingEvaluation({ id: evaluationId, band, taskType, contentText, chartFacts })
    state.writing.evaluations[attemptId] = { ...evaluation, attemptId }
    const submittedAt = attempt?.submittedAt || new Date().toISOString()
    const item = {
      id: attemptId,
      activity: 'writing',
      title: (attempt?.promptSnapshot || 'Writing practice').slice(0, 90),
      status: 'completed',
      mode: attempt?.mode || 'freeform',
      submittedAt,
      durationMs: 1_800_000,
      scoreValue: band,
      scoreScale: 'band9',
      scoreLabel: 'Overall Band',
      scoreDisplay: band.toFixed(1),
      taskType,
      sessionId: attemptId,
    }
    state.history.items = [item, ...state.history.items.filter((row) => row.id !== attemptId)]
    state.history.details[attemptId] = writingDetail(item, band, {
      contentText,
      promptSnapshot: attempt?.promptSnapshot ?? draft?.promptSnapshot,
      chartFacts,
      chartImage: taskType === 'task1' ? topic?.imagePath : null
    }, evaluation)
  }
  EVAL_EVENT_TEMPLATE.forEach((step, index) => {
    const delay = 400 * (index + 1)
    const timer = setTimeout(() => {
      const event = { ...step, sequence: index + 1, evaluationId }
      events.push(event)
      state.writing.events[evaluationId] = events
      const live = ownOf(state.writing.evaluations, attemptId)
      if (live?.id === evaluationId && step.stage) live.stage = step.stage
      if (step.eventType === 'completed') finish()
      if (channel) host.send(channel, index, event)
    }, delay)
    state.writing.timers[evaluationId] = [...(state.writing.timers[evaluationId] || []), timer]
  })
}

// ------------------------------------------------------------ listening ----

/** Mirrors TimerState::elapsed_ms (anchor, paused offset, current pause). */
function timerElapsedMs(timer, nowMs) {
  if (!timer) return 0
  let elapsed = Math.max(0, nowMs - (Number(timer.anchorMs) || 0))
  elapsed = Math.max(0, elapsed - (Number(timer.pausedOffsetMs) || 0))
  if (!timer.running && timer.pausedAtMs != null && nowMs > timer.pausedAtMs) {
    elapsed = Math.max(0, elapsed - (nowMs - timer.pausedAtMs))
  }
  return elapsed
}

/** Lowercase trimmed tokens of an answer value, mirroring scoring.rs split_answer_tokens. */
const normalizedTokens = (value) => answerTokens(value).map((token) => token.toLowerCase())

/** Case-insensitive set equality, mirroring scoring.rs compare_token_sets. */
function sameTokenSet(left, right) {
  const a = new Set(normalizedTokens(left))
  const b = new Set(normalizedTokens(right))
  return a.size === b.size && [...a].every((token) => b.has(token))
}

/** Mirrors scoring.rs compare_answer -> is_correct. */
function choiceAnswerIsCorrect(user, correct, control) {
  const actual = normalizedTokens(user)
  const expected = normalizedTokens(correct)
  if (!actual.length || !expected.length) return false
  switch (matchModeOf(correct, control)) {
    case 'set':
      return sameTokenSet(actual, expected)
    case 'alternatives':
      return actual.length === 1 ? expected.includes(actual[0]) : sameTokenSet(actual, expected)
    default:
      return actual.length > 1 || expected.length > 1 ? sameTokenSet(actual, expected) : actual[0] === expected[0]
  }
}

/** Mirrors scoring.rs question_weight: a checkbox set is worth its required answers. */
const choiceQuestionWeight = (correct, control) => (Array.isArray(correct) && control === 'checkbox'
  ? Math.max(1, answerTokens(correct).length)
  : 1)

/** Mirrors listening::question_kinds::load_kinds: questionId -> group kind. */
function listeningQuestionKinds(payload) {
  const kinds = {}
  for (const group of payload?.questionGroups || []) {
    if (!group?.kind) continue
    for (const questionId of group.questionIds || []) {
      if (questionId) kinds[questionId] = group.kind
    }
  }
  return kinds
}

/** Mirrors listening::attempt::match_control: only multi_choice is a checkbox set. */
const listeningControl = (kind) => (kind === 'multi_choice' ? 'checkbox' : undefined)

/** Mirrors reading::attempt::answers_to_vec: keyed answers plus marked/timeline ids. */
function listeningDraftAnswers(cmd) {
  const given = cmd.answers && typeof cmd.answers === 'object' && !Array.isArray(cmd.answers) ? cmd.answers : {}
  const progress = new Map()
  for (const entry of cmd.questionTimeline || []) {
    const questionId = String(entry?.questionId || '').trim()
    if (questionId) progress.set(questionId, entry)
  }
  const questionIds = Object.keys(given)
  for (const questionId of [...(cmd.markedQuestions || []), ...progress.keys()]) {
    if (!questionIds.includes(questionId)) questionIds.push(questionId)
  }
  return questionIds.map((questionId) => {
    const entry = progress.get(questionId)
    return {
      questionId,
      answer: hasOwn(given, questionId) ? given[questionId] : null,
      weight: 1,
      changeCount: entry?.changeCount ?? 0,
      visitCount: entry?.visitCount ?? 0,
      elapsedMs: entry?.elapsedMs ?? 0,
      marked: (cmd.markedQuestions || []).includes(questionId),
      ...(entry?.answeredAt ? { answeredAt: entry.answeredAt } : {}),
    }
  })
}

/**
 * Mirrors crates/ielts-db save_listening_draft -> AttemptRecord. The wire
 * record has no timerSnapshot and no idempotencyKey: the timer is folded into
 * durationMs here, exactly like the Rust command. One record is stored and
 * returned by both save and get_open so the two commands cannot drift.
 */
function listeningDraftRecord(state, cmd) {
  const previous = ownOf(state.listening.drafts, cmd.attemptId)
  const asset = state.listening.assets.find((entry) => entry.id === cmd.assetId)
  const nowMs = Date.now()
  return {
    schemaVersion: 1,
    id: cmd.attemptId,
    activity: 'listening',
    assetId: cmd.assetId,
    mode: 'single',
    status: 'draft',
    startedAt: previous?.startedAt || new Date(nowMs).toISOString(),
    durationMs: timerElapsedMs(cmd.timerSnapshot, nowMs),
    titleSnapshot: cmd.titleSnapshot || asset?.title || null,
    answers: listeningDraftAnswers(cmd),
    annotations: [],
  }
}

/**
 * Mirrors crates/ielts-db ListeningSubmitResult and the AttemptRecord wire
 * shape: weighted scoring over questionOrder, an empty string for a blank slot,
 * and the kind plus timeline fields on every answer row.
 */
function recordListeningSubmission(state, cmd) {
  const entry = ownOf(state.listening.payloads, cmd.assetId)
  if (!entry) throw fail('listening.error', `listening asset not found: ${cmd.assetId}`)
  const payload = entry.payload
  const key = payload.answerKey || {}
  const kinds = listeningQuestionKinds(payload)
  const questionIds = Array.isArray(payload.questionOrder) ? payload.questionOrder : Object.keys(key)
  const progress = new Map()
  for (const item of cmd.questionTimeline || []) {
    const questionId = String(item?.questionId || '').trim()
    if (questionId) progress.set(questionId, item)
  }
  const marked = cmd.markedQuestions || []
  const attemptId = cmd.attemptId || idFrom('listening')
  const submittedAt = new Date().toISOString()
  let correctCount = 0
  let questionCount = 0
  const answers = questionIds.map((questionId) => {
    const kind = kinds[questionId] || null
    const correct = ownOf(key, questionId)
    const control = listeningControl(kind)
    const answer = hasOwn(cmd.answers, questionId) ? cmd.answers[questionId] : ''
    const weight = choiceQuestionWeight(correct, control)
    const isCorrect = choiceAnswerIsCorrect(answer, correct, control)
    questionCount += weight
    if (isCorrect) correctCount += weight
    const timeline = progress.get(questionId)
    return {
      questionId,
      answer,
      isCorrect,
      weight,
      questionKind: kind,
      changeCount: timeline?.changeCount ?? 0,
      visitCount: timeline?.visitCount ?? 0,
      elapsedMs: timeline?.elapsedMs ?? 0,
      marked: marked.includes(questionId),
      answeredAt: timeline?.answeredAt || submittedAt,
    }
  })
  const scoreValue = questionCount ? correctCount / questionCount : 0
  const startedAt = new Date(Date.parse(submittedAt) - (cmd.durationMs ?? 0)).toISOString()
  const attempt = {
    schemaVersion: 1,
    id: attemptId,
    activity: 'listening',
    mode: 'single',
    suiteId: null,
    status: 'completed',
    startedAt,
    submittedAt,
    completedAt: submittedAt,
    durationMs: cmd.durationMs ?? 0,
    scoreValue,
    scoreScale: 'ratio',
    correctCount,
    questionCount,
    assetId: cmd.assetId,
    titleSnapshot: cmd.titleSnapshot || entry.asset?.title || 'Listening practice',
    answers,
    annotations: [],
  }
  state.listening.drafts[attemptId] = { ...attempt }
  const summary = { id: attemptId, activity: 'listening', mode: 'single', status: 'completed',
    title: attempt.titleSnapshot, assetId: cmd.assetId, sessionId: attemptId, durationMs: attempt.durationMs,
    occurredAt: submittedAt, correctCount, questionCount, scoreValue, scoreScale: 'ratio' }
  state.history.items = [summary, ...state.history.items.filter(row => row.id !== attemptId)]
  state.history.details[attemptId] = { summary, attempt: clone(attempt) }
  return { attempt, scoreValue, correctCount, questionCount, idempotentReplay: false }
}

// ------------------------------------------------------------ handlers ----

const JIUFEN_DEMO_ALBUM = { id: 'mock-zjia', title: 'Z家阅读12月高频' }
const JIUFEN_DEMO_HOTLIST = { albumId: 'mock-7-day-ranking', slotKey: 'reading-P2', part: 'P2' }
const JIUFEN_DEMO_ROWS = [
  { id: '2017137445860642818', title: 'A Brief History of Humans and Food', parts: ['P1'], averageAccuracy: 0.7385 },
  { id: '2061672455014027265', title: 'The return of the black-footed ferret', parts: ['P2'], averageAccuracy: 0.6872,
    hotlist: [{ ...JIUFEN_DEMO_HOTLIST, rank: 1, averageAccuracy: 0.6872 }] },
  { id: '2059138245116624897', title: 'War of the Plants', parts: ['P2'], averageAccuracy: 0.5994,
    hotlist: [{ ...JIUFEN_DEMO_HOTLIST, rank: 2, averageAccuracy: 0.5994 }] },
  { id: 'mock-online-p3', title: 'The changing shape of cities', parts: ['P3'], averageAccuracy: 0.712, albums: [] }
].map(row => ({ channel: 'reading', available: true, albums: [JIUFEN_DEMO_ALBUM], ...row }))

function mockOnlineSuites(state) {
  const suites = new Map()
  const keys = new Map()
  const fixtures = { P1: 'p1-medium-63', P2: 'p2-high-235', P3: 'p3-high-229' }

  function open(id) {
    const suite = suites.get(id)
    if (!suite) throw fail('online_suite.not_found', '这条套卷记录不存在。')
    return suite
  }

  function describe(suite) {
    const { id, status, createdAt, completedAt, slots } = suite
    return { id, status, createdAt, completedAt, titles: slots.map(slot => slot.title),
      correct: slots.reduce((sum, slot) => sum + (slot.correct || 0), 0),
      total: slots.reduce((sum, slot) => sum + (slot.total || 0), 0) }
  }

  function snapshot(suite) {
    return { ...describe(suite), slots: suite.slots.map(slot => {
      const { source, availableAt, ...summary } = slot
      if (slot.status === 'pending' && Date.now() >= availableAt) slot.status = 'ready'
      if (slot.status === 'pending') return summary
      const { answerKey, reviewExplanations, studyMaterial, ...payload } = source
      return { ...summary, status: slot.status, payload }
    }) }
  }

  function create(selections, idempotencyKey, previous) {
    if (idempotencyKey && keys.has(idempotencyKey)) return snapshot(open(keys.get(idempotencyKey)))
    const suite = { id: idFrom('online-suite'), status: 'active', createdAt: new Date().toISOString(), completedAt: null,
      slots: selections.map((selection, index) => {
        const assetId = selection.provider === 'jiufen' ? fixtures[selection.part] : selection.assetId
        const source = previous?.[index]?.source || ownOf(state.reading.payloads, assetId)?.payload
        if (!source) throw fail('online_suite.missing', '这篇题暂时无法加载。')
        const ready = index === 0 || previous
        return { ...selection, source, availableAt: Date.now() + 3000 * index,
          status: ready ? 'ready' : 'pending', answers: {}, durationMs: 0 }
      }) }
    suites.set(suite.id, suite)
    if (idempotencyKey) keys.set(idempotencyKey, suite.id)
    return snapshot(suite)
  }

  function save(suiteId, part, answers, durationMs) {
    const slot = open(suiteId).slots.find(item => item.part === part)
    if (slot?.status !== 'ready') throw fail('online_suite.not_editable', '这篇题目前不可编辑。')
    if (durationMs < slot.durationMs) return
    if (answers != null) slot.answers = clone(answers)
    slot.durationMs = durationMs
  }

  function submit(suiteId, part, answers, durationMs) {
    const suite = open(suiteId)
    snapshot(suite)
    const slots = part ? suite.slots.filter(slot => slot.part === part) : suite.slots
    for (const slot of slots) {
      if (slot.status === 'completed') continue
      if (slot.status !== 'ready') throw fail('online_suite.not_ready', '请等题面加载完成后交卷。')
      if (part && answers) save(suiteId, part, answers, durationMs)
      const { answerKey, reviewExplanations, studyMaterial } = slot.source
      const rows = Object.entries(answerKey).map(([questionId, correctAnswer]) => {
        const userAnswer = slot.answers[questionId]
        const expected = answerTokens(correctAnswer)
        const actual = answerTokens(userAnswer)
        const isCorrect = matchModeOf(correctAnswer, slot.source.interactionModel?.[questionId]?.control) === 'set'
          ? expected.length === actual.length && expected.every(token => actual.some(a => sameAnswer(a, token)))
          : actual.some(a => expected.some(token => sameAnswer(a, token)))
        return { questionId, userAnswer, correctAnswer, isCorrect }
      })
      Object.assign(slot, { status: 'completed', review: { answerKey, reviewExplanations, studyMaterial, rows },
        correct: rows.filter(row => row.isCorrect).length, total: rows.length, receiptId: `${suiteId}:${slot.part}` })
    }
    if (suite.slots.every(slot => slot.status === 'completed')) {
      suite.status = 'completed'
      suite.completedAt ||= new Date().toISOString()
    }
    return snapshot(suite)
  }

  return { create, save, submit, get: id => snapshot(open(id)), list: () => [...suites.values()].reverse().map(describe),
    restart: (id, key) => {
      const { slots } = open(id)
      return create(slots.map(({ provider, assetId, part, title }) => ({ provider, assetId, part, title })), key, slots)
    } }
}

export function createHandlers(state, host) {
  const checklist = createChecklist(fail, () => state.history.items)
  const notebook = state.notebook
  const dayMoods = createDayMoods(fail, notebook.journals, () => state.history.items)
  const reviewQueue = createReviewQueue(fail, () => state.history.items.map(item => ({ ...state.history.details[item.id]?.attempt, ...item })))
  const soul = state.soul
  const preferences = []
  const reports = weeklyReports()
  const coachFeedback = []
  const memoryCards = Object.create(null)
  let coachThreadId = 'coach-thread'
  let jiufenConnected = host.jiufenCatalogDemo === true
  const vocabulary = new Map()
  const onlineSuites = mockOnlineSuites(state)
  const localSuites = mockLocalReadingSuites(state, { clone, fail, idFrom, readingDraftRecord, readingQuestionWeight, recordReadingSubmission })

  const sessionStub = (kind) => (args) => ({ id: `${kind}-mock`, kind, status: 'active', ...args?.cmd, startedAt: new Date().toISOString() })

  const shown = item => ({ ...item, dictated: (state.dictationAnswers ?? []).some(row => row.itemId === item.id) })

  /** The first answer of a word on a local day schedules it. */
  const reviewWord = (item, grade, at) => {
    if (![0, 1, 2, 3].includes(grade)) throw fail('vocab.invalid_grade', '无效的复习评分')
    const review = advance(item.review, grade, at)
    if (review) vocabulary.set(item.id, { ...item, review })
    return Boolean(review)
  }

  const libraryFlags = new Map()
  const seedReadingAssets = state.reading.assets.slice(0, 3)
  if (seedReadingAssets[0]) libraryFlags.set(`reading:${seedReadingAssets[0].id}`, { isFavorite: true, isManuallyDone: false })
  if (seedReadingAssets[2]) libraryFlags.set(`reading:${seedReadingAssets[2].id}`, { isFavorite: false, isManuallyDone: true })

  function buildLibraryProgress(activity) {
    const byAsset = new Map()
    const ensure = (assetId) => {
      if (!byAsset.has(assetId)) {
        const flags = libraryFlags.get(`${activity}:${assetId}`) || { isFavorite: false, isManuallyDone: false }
        byAsset.set(assetId, {
          assetId,
          attemptCount: 0,
          timedAttemptCount: 0,
          totalDurationMs: 0,
          accuracySum: 0,
          accuracyCount: 0,
          isFavorite: Boolean(flags.isFavorite),
          isManuallyDone: Boolean(flags.isManuallyDone),
        })
      }
      return byAsset.get(assetId)
    }

    for (const item of state.history.items) {
      if (item.activity !== activity || !item.assetId) continue
      const row = ensure(item.assetId)
      row.attemptCount += 1
      const durationMs = Number(item.durationMs ?? item.elapsedMs ?? 0)
      if (durationMs > 0) {
        row.timedAttemptCount += 1
        row.totalDurationMs += durationMs
      }
      const total = Number(item.totalCount ?? item.total ?? 0)
      const correct = Number(item.correctCount ?? item.correct ?? 0)
      if (item.scoreScale === 'ratio' && Number.isFinite(Number(item.scoreValue))) {
        row.accuracySum += Number(item.scoreValue)
        row.accuracyCount += 1
      } else if (total > 0) {
        row.accuracySum += correct / total
        row.accuracyCount += 1
      }
    }

    for (const [key] of libraryFlags) {
      if (!key.startsWith(`${activity}:`)) continue
      ensure(key.slice(activity.length + 1))
    }

    return [...byAsset.values()].map((row) => ({
      assetId: row.assetId,
      attemptCount: row.attemptCount,
      averageDurationMs: row.timedAttemptCount > 0 ? Math.round(row.totalDurationMs / row.timedAttemptCount) : null,
      timedAttemptCount: row.timedAttemptCount,
      totalDurationMs: row.totalDurationMs,
      averageAccuracy: row.accuracyCount > 0 ? row.accuracySum / row.accuracyCount : null,
      isFavorite: row.isFavorite,
      isManuallyDone: row.isManuallyDone,
    }))
  }

  let tablet = false
  const tabletStatus = () => ({
    running: tablet, device: null, pairingCode: tablet ? '123456' : '',
    addresses: tablet ? [{ ip: '192.168.1.10', url: 'http://192.168.1.10:47821/' }] : []
  })
  const storage = { database: 64 << 20, wal: 2 << 20, attachments: 8 << 20, snapshots: 96 << 20,
    syncBackups: { pairings: 1, decisions: 1, bytes: 36 << 20 },
    operational: 1 << 20, free: 2 << 20, attempts: 52, maintained: null, canCompact: false }
  const clearTokens = new Map()
  const restorePlans = new Map()
  const handlers = {
    lan_status: tabletStatus,
    lan_start: () => { tablet = true; return tabletStatus() },
    lan_stop: () => { tablet = false; return tabletStatus() },
    lan_disconnect: tabletStatus,
    practice_library_progress: ({ activity }) => buildLibraryProgress(activity),
    practice_library_update_flags: ({ cmd }) => {
      const key = `${cmd.activity}:${cmd.assetId}`
      const prev = libraryFlags.get(key) || { isFavorite: false, isManuallyDone: false }
      const next = {
        isFavorite: cmd.isFavorite ?? prev.isFavorite,
        isManuallyDone: cmd.isManuallyDone ?? prev.isManuallyDone,
      }
      libraryFlags.set(key, next)
      return { ...next }
    },
    // plug/jiufen commands. Rust returns bare values (Result<bool, String>,
    // Catalog) and src/api/jiufen.js consumes core invoke directly without
    // unwrapping the CommandResponse envelope, so these payloads must go out
    // bare via bare() — an envelope here is truthy garbage that breaks
    // plug/jiufen/library.js (rows becomes the envelope, remoteCards crashes
    // and the overview renders blank). The catalog demo is enabled by ?mockJiufen=1.
    jiufen_restore: () => bare(jiufenConnected),
    jiufen_is_connected: () => bare(jiufenConnected),
    jiufen_library: () => bare({ items: jiufenConnected ? JIUFEN_DEMO_ROWS : [], warning: null }),
    jiufen_disconnect: () => { jiufenConnected = false; return bare(null) },
    reading_list_assets: () => clone(state.reading.assets),
    reading_get_asset_payload: ({ assetId }) => {
      const entry = ownOf(state.reading.payloads, assetId)
      if (!entry) throw fail('reading.asset_not_found', `asset not found: ${assetId}`)
      return clone(entry)
    },
    reading_pick_practice_asset: ({ cmd }) => {
      const pool = state.reading.assets.filter((asset) => !asset.pdfOnly && (!cmd?.category || asset.category === cmd.category))
      const pick = pool[Math.floor(Math.random() * pool.length)] || state.reading.assets[0]
      return { assetId: pick.id }
    },
    reading_get_pdf_data_url: () => null,
    reading_export_archive: () => ({ schemaVersion: 1, activity: 'reading', exportedAt: new Date().toISOString(), count: 0, submissions: [] }),
    reading_import_archive: () => ({ committed: true, imported: 0, failed: 0 }),
    reading_save_draft: ({ cmd }) => {
      const now = new Date().toISOString()
      const previous = ownOf(state.reading.drafts, cmd.attemptId)
      const draft = { ...cmd, startedAt: previous?.startedAt || now, updatedAt: now }
      state.reading.drafts[cmd.attemptId] = draft
      return readingDraftRecord(draft)
    },
    reading_get_open_draft: ({ assetId, suiteId, endlessSessionId, attemptId }) => {
      if (suiteId) return localSuites.draft({ assetId, suiteId, attemptId })
      if (endlessSessionId) return null
      const matches = Object.values(state.reading.drafts)
        .filter(draft => !draft.suiteId && draft.assetId === assetId && (!attemptId || draft.attemptId === attemptId))
      const draft = matches.sort((a, b) => b.startedAt.localeCompare(a.startedAt))[0]
      return draft ? { attempt: readingDraftRecord(draft), timer: draft.timerSnapshot ?? null } : null
    },
    reading_patch_answer: ({ attemptId, questionId, answer, marked }) => {
      const draft = ownOf(state.reading.drafts, attemptId)
      if (draft) {
        draft.answers = { ...(draft.answers || {}), [questionId]: answer }
        draft.markedQuestions = marked ? [...new Set([...(draft.markedQuestions || []), questionId])] : (draft.markedQuestions || []).filter((id) => id !== questionId)
      }
      return true
    },
    reading_submit_attempt: ({ cmd }) => recordReadingSubmission(state, cmd),
    listening_list_assets: () => clone(state.listening.assets),
    listening_get_asset_payload: ({ assetId }) => {
      const entry = ownOf(state.listening.payloads, assetId)
      if (!entry) throw fail('listening.error', `listening asset not found: ${assetId}`)
      return clone(entry.payload)
    },
    listening_save_draft: ({ cmd }) => {
      const attempt = listeningDraftRecord(state, cmd)
      state.listening.drafts[cmd.attemptId] = attempt
      return clone(attempt)
    },
    // Same query as crates/ielts-db get_open_listening_draft: newest open
    // (draft/active) single attempt for the asset, or null.
    listening_get_open_draft: ({ assetId }) => {
      const open = Object.values(state.listening.drafts)
        .filter((entry) => entry.assetId === assetId && (entry.status === 'draft' || entry.status === 'active'))
        .sort((left, right) => String(right.startedAt || '').localeCompare(String(left.startedAt || '')))
      return open.length ? clone(open[0]) : null
    },
    listening_submit_attempt: ({ cmd }) => recordListeningSubmission(state, cmd),
    suite_create: ({ cmd }) => localSuites.create(cmd),
    suite_prepare: ({ cmd }) => localSuites.prepare(cmd),
    suite_start: ({ cmd }) => localSuites.start(cmd),
    suite_get: ({ suiteId }) => localSuites.get(suiteId),
    suite_list_active: () => localSuites.active(),
    suite_save_progress: ({ cmd }) => localSuites.progress(cmd),
    suite_submit_all: ({ cmd }) => localSuites.submitAll(cmd.suiteId),
    suite_get_review: ({ suiteId }) => localSuites.review(suiteId),
    suite_compare: ({ suiteId }) => localSuites.compare(suiteId),
    suite_restart: ({ cmd }) => localSuites.restart(cmd),
    suite_get_ai_review: ({ suiteId }) => localSuites.aiReview(suiteId),
    suite_run_ai_review: ({ suiteId }) => localSuites.aiReview(suiteId, true),
    reading_suite_owner: ({ attemptId }) => ownOf(state.history.details, attemptId)?.attempt?.suiteId
      || ownOf(state.reading.drafts, attemptId)?.suiteId || null,
    online_suite_create: ({ selections, idempotencyKey }) => bare(onlineSuites.create(selections, idempotencyKey)),
    online_suite_get: ({ suiteId, progressOnly }) => {
      const suite = onlineSuites.get(suiteId)
      return bare(progressOnly ? {
        readyCount: suite.slots.filter(slot => slot.payload).length,
        loading: suite.slots.some(slot => slot.status === 'loading')
      } : suite)
    },
    online_suite_list: () => bare(onlineSuites.list()),
    online_suite_retry: ({ suiteId }) => bare(onlineSuites.get(suiteId)),
    online_suite_save: ({ suiteId, part, answers, durationMs }) => bare(onlineSuites.save(suiteId, part, answers, durationMs) ?? null),
    online_suite_submit: ({ suiteId, part, answers, durationMs }) => bare(onlineSuites.submit(suiteId, part, answers, durationMs)),
    online_suite_restart: ({ suiteId, idempotencyKey }) => bare(onlineSuites.restart(suiteId, idempotencyKey)),
    suite_submit_passage: ({ cmd }) => localSuites.submitPassage(cmd),
    suite_save_passage_draft: ({ cmd }) => localSuites.saveDraft(cmd),
    suite_cancel: ({ suiteId }) => localSuites.cancel(suiteId),
    endless_create: sessionStub('endless'),
    endless_get: ({ sessionId }) => ({ id: sessionId, kind: 'endless', status: 'active', passages: [] }),
    endless_list_active: () => [],
    endless_save_passage_draft: () => ({ status: 'in_progress' }),
    endless_cancel: ({ sessionId }) => ({ id: sessionId, status: 'cancelled' }),
    endless_advance: ({ sessionId }) => ({ id: sessionId, status: 'active' }),
    endless_submit: () => ({ status: 'completed' }),
    memorize_create: sessionStub('memorize'),
    memorize_finish: ({ attemptId }) => ({ id: attemptId, status: 'completed' }),
    list_history: ({ query = {} }) => {
      const matches = sortNewestFirst(filterHistory(state.history.items, query))
      const limit = Math.max(1, Math.min(200, Number(query.limit ?? 20)))
      const offset = Number(query.offset ?? 0)
      const nextCursor = offset + limit < matches.length ? String(offset + limit) : null
      return { items: clone(matches.slice(offset, offset + limit)), total: matches.length, limit, offset, nextCursor, snapshotVersion: JSON.stringify(matches) }
    },
    history_activity_days: ({ startDay = null, endDay = null } = {}) => {
      const pad = (value) => String(value).padStart(2, '0')
      const counts = new Map()
      for (const item of state.history.items) {
        const at = new Date(item.submittedAt || '')
        if (item.status !== 'completed' || Number.isNaN(at.getTime())) continue
        const day = `${at.getFullYear()}-${pad(at.getMonth() + 1)}-${pad(at.getDate())}`
        if ((startDay && day < startDay) || (endDay && day > endDay)) continue
        const key = `${day}|${item.activity}`
        counts.set(key, (counts.get(key) || 0) + 1)
      }
      return [...counts].map(([key, count]) => ({ day: key.split('|')[0], activity: key.split('|')[1], count }))
        .sort((a, b) => a.day.localeCompare(b.day))
    },
    get_history_detail: ({ attemptId }) => {
      const detail = ownOf(state.history.details, attemptId)
      if (!detail) throw fail('history.not_found', `attempt not found: ${attemptId}`)
      const result = clone(detail)
      if (state.subscriptions.scenario === 'degraded_writing' && result.evaluation) {
        result.evaluation.status = 'degraded'
        delete result.evaluation.feedback
        result.evaluation.degradation = { stage: 'reviewing', reason: '详解未生成', missing: ['feedback'] }
        if (attemptId === 'writing-attempt-02') result.evaluation.degradation.suggestApiKey = true
      }
      return result
    },
    history_writing_statistics: () => writingStatistics(state),
    history_question_statistics: ({ widget } = {}) => {
      if (widget?.projection === 'passages') return passageStatistics(state, widget?.filters)
      if (widget?.projection === 'radar') return radarStatistics(state, widget?.filters)
      return questionStatistics(state)
    },
    export_history: ({ cmd }) => {
      const items = sortNewestFirst(filterHistory(state.history.items, cmd?.query))
      const format = cmd?.format || 'csv'
      return { format, body: historyExportBody(items, format), recordCount: items.length, total: items.length, truncated: false }
    },
    delete_history_attempts: ({ cmd }) => {
      const ids = new Set(cmd?.attemptIds || [])
      const before = state.history.items.length
      state.history.items = state.history.items.filter((item) => !ids.has(item.id))
      for (const id of ids) localSuites.remove(id)
      return before - state.history.items.length
    },
    history_issue_clear_token: ({ cmd, expectedVersion }) => {
      const ids = clearableIds(state, cmd?.activity)
      if (expectedVersion !== JSON.stringify(ids)) {
        throw fail('history.scope_changed', 'The selected records changed.')
      }
      const token = idFrom('clear')
      clearTokens.set(token, { activity: cmd?.activity || null, version: expectedVersion })
      return {
        token,
        expiresAt: new Date(Date.now() + 30 * 60_000).toISOString(),
        clearableCount: ids.length
      }
    },
    clear_history: ({ cmd }) => {
      const activity = cmd?.activity || null
      const confirmed = clearTokens.get(cmd?.token)
      clearTokens.delete(cmd?.token)
      if (confirmed?.activity !== activity) throw fail('history.clear_token', 'clear confirmation is missing')
      if (confirmed.version !== JSON.stringify(clearableIds(state, activity))) {
        throw fail('history.scope_changed', 'The selected records changed.')
      }
      const before = state.history.items.length
      for (const item of state.history.items) {
        if (item.mode === 'suite' && (!activity || item.activity === activity)) localSuites.remove(item.id)
      }
      state.history.items = state.history.items.filter((item) => item.mode === 'memorize' || (activity && item.activity !== activity))
      return before - state.history.items.length
    },
    writing_topic_list: ({ query = {} }) => {
      const search = String(query.search || '').toLowerCase()
      const rows = state.topics.filter((topic) => (!query.taskType || topic.taskType === query.taskType)
        && (!query.category || topic.category === query.category)
        && (!query.difficulty || topic.difficulty === query.difficulty)
        && (!search || topic.titleJson.toLowerCase().includes(search)))
      const offset = Number(query.offset || 0)
      const limit = Number(query.limit || 12)
      return { items: clone(rows.slice(offset, offset + limit)), total: rows.length, limit, offset }
    },
    writing_topic_get: ({ id }) => clone(state.topics.find((topic) => topic.id === id) || null),
    writing_topic_upsert: ({ cmd }) => {
      const existing = cmd.id ? state.topics.find((topic) => topic.id === cmd.id) : null
      const prior = Date.parse(existing?.updatedAt)
      const now = new Date(Number.isFinite(prior) ? Math.max(Date.now(), prior + 1) : Date.now()).toISOString()
      const image = cmd.imagePath || null
      const chartFacts = writingChartFacts(cmd.chartFacts)
      if (existing) {
        Object.assign(existing, {
          taskType: cmd.taskType, category: cmd.category, difficulty: cmd.difficulty, titleJson: cmd.titleJson,
          imagePath: image, chartFacts, isOfficial: cmd.isOfficial ?? existing.isOfficial, updatedAt: now,
        })
        return clone(existing)
      }
      const created = {
        id: cmd.id || idFrom('topic'), taskType: cmd.taskType, category: cmd.category, difficulty: cmd.difficulty,
        titleJson: cmd.titleJson, imagePath: image, chartFacts, isOfficial: Boolean(cmd.isOfficial), usageCount: 0, createdAt: now, updatedAt: now,
      }
      state.topics.unshift(created)
      return clone(created)
    },
    writing_topic_delete: ({ id }) => {
      const before = state.topics.length
      state.topics = state.topics.filter((topic) => topic.id !== id)
      return state.topics.length < before
    },
    writing_topic_import: ({ cmd }) => {
      let created = 0
      const topics = (cmd?.topics || []).map((topic) => ({
        ...topic, chartFacts: writingChartFacts(topic.chartFacts),
      }))
      for (const topic of topics) {
        const now = new Date().toISOString()
        state.topics.unshift({ id: topic.id || idFrom('topic'), taskType: topic.taskType, category: topic.category, difficulty: topic.difficulty, titleJson: topic.titleJson, imagePath: topic.imagePath || null, chartFacts: topic.chartFacts, isOfficial: false, usageCount: 0, createdAt: now, updatedAt: now })
        created += 1
      }
      return { created, updated: 0 }
    },
    writing_topic_statistics: () => ({
      total: state.topics.length,
      byTaskType: ['task1', 'task2'].map((taskType) => ({ taskType, count: state.topics.filter((topic) => topic.taskType === taskType).length })),
    }),
    prompt_points_list: () => clone(PROMPT_POINTS),
    prompt_profiles_state: () => promptProfilesState(state),
    prompt_profile_item_get: ({ pointId }) => ({ body: activePromptProfile(state)?.items[pointId] || '' }),
    prompt_profile_item_save: ({ pointId, body }) => {
      if (!PROMPT_POINTS.some((point) => point.pointId === pointId)) throw fail('prompt.unknown_point', '未知的提示词位置')
      const text = String(body ?? '').trim()
      const maxChars = PROMPT_POINTS.find((point) => point.pointId === pointId).maxChars
      if (text.length > maxChars) throw fail('prompt.too_long', `提示词不能超过 ${maxChars} 字`)
      const profile = activePromptProfile(state) || createPromptProfile(state, null)
      if (text) profile.items[pointId] = text
      else delete profile.items[pointId]
      profile.updatedAt = new Date().toISOString()
      return promptProfilesState(state)
    },
    prompt_profile_create: ({ name }) => {
      const trimmed = String(name ?? '').trim()
      if (!trimmed) throw fail('prompt.invalid_name', '快照名称不能为空')
      createPromptProfile(state, trimmed, activePromptProfile(state))
      return promptProfilesState(state)
    },
    prompt_profile_activate: ({ id }) => {
      requirePromptProfile(state, id)
      state.promptProfiles.activeId = id
      return promptProfilesState(state)
    },
    prompt_profile_rename: ({ id, name }) => {
      requirePromptProfile(state, id).name = String(name || '').trim() || null
      return promptProfilesState(state)
    },
    prompt_profile_delete: ({ id }) => {
      requirePromptProfile(state, id)
      const store = state.promptProfiles
      store.profiles = store.profiles.filter((profile) => profile.id !== id)
      if (store.activeId === id) {
        const latest = [...store.profiles].sort((a, b) => String(b.updatedAt).localeCompare(String(a.updatedAt)))[0]
        store.activeId = latest?.id ?? null
      }
      return promptProfilesState(state)
    },
    writing_save_draft: ({ cmd, expectedDraft }) => {
      const current = ownOf(state.writing.drafts, cmd.attemptId)
      if (expectedDraft != null && (!current || Object.keys(current).some(key => current[key] !== expectedDraft[key]))) {
        throw fail('writing.error', 'writing draft changed before cleanup')
      }
      const chartFacts = writingChartFacts(cmd.chartFacts)
      const draft = {
        attemptId: cmd.attemptId, mode: cmd.mode, assetId: cmd.assetId ?? null,
        contentText: cmd.contentText || '', promptSnapshot: cmd.promptSnapshot ?? null,
        chartFacts: cmd.taskType === 'task1' && !cmd.assetId ? chartFacts : null,
        taskType: cmd.taskType ?? null,
        wordCount: String(cmd.contentText || '').trim().split(/\s+/).filter(Boolean).length,
        durationMs: cmd.durationMs ?? current?.durationMs ?? 0,
        updatedAt: new Date().toISOString(),
      }
      state.writing.drafts[cmd.attemptId] = draft
      return clone(draft)
    },
    writing_get_draft: ({ attemptId }) => clone(ownOf(state.writing.drafts, attemptId) ?? null),
    writing_clone_draft: ({ cmd }) => {
      const source = ownOf(state.writing.drafts, cmd.sourceAttemptId)
      if (!source) throw fail('writing.draft_not_found', 'draft not found')
      const attemptId = idFrom('attempt')
      const copy = { ...source, attemptId, updatedAt: new Date().toISOString() }
      state.writing.drafts[attemptId] = copy
      return clone(copy)
    },
    writing_submit_attempt: ({ cmd, expectedCatalogChart }) => {
      const draft = ownOf(state.writing.drafts, cmd.attemptId) || { contentText: '', promptSnapshot: null, mode: 'freeform' }
      const existing = ownOf(state.writing.attempts, cmd.attemptId)
      if (existing) return clone(existing)
      const topic = state.topics.find((row) => row.id === draft.assetId)
      if (expectedCatalogChart && (draft.taskType !== 'task1' || draft.mode !== 'bank'
        || topic?.taskType !== 'task1' || topic.id !== expectedCatalogChart.topicId
        || topic.updatedAt !== expectedCatalogChart.updatedAt)) {
        throw fail('writing.topic_changed', '题库题目或图表已更新，请重新选择题目后提交。')
      }
      const chartFactsSnapshot = draft.taskType === 'task1'
        ? (draft.assetId ? topic?.chartFacts : draft.chartFacts) ?? null
        : null
      draft.chartFacts = chartFactsSnapshot
      const attempt = {
        id: cmd.attemptId, attemptId: cmd.attemptId, status: 'submitted', submittedAt: new Date().toISOString(),
        mode: draft.mode, promptSnapshot: draft.promptSnapshot, contentText: draft.contentText,
        taskType: draft.taskType, chartFactsSnapshot, assetId: draft.assetId,
      }
      state.writing.attempts[cmd.attemptId] = attempt
      return clone(attempt)
    },
    writing_start_evaluation: ({ cmd, onEvent }) => {
      const evaluationId = `eval-${cmd.attemptId}-${Date.now().toString(36)}`
      const taskType = cmd.taskType || ownOf(state.writing.attempts, cmd.attemptId)?.taskType || 'task2'
      state.writing.events[evaluationId] = []
      state.writing.evaluations[cmd.attemptId] = { id: evaluationId, status: 'running', stage: 'preparing', taskType, attemptId: cmd.attemptId }
      emitEvaluation(state, host, evaluationId, cmd.attemptId, onEvent, taskType)
      return { evaluationId, attemptId: cmd.attemptId, status: 'running' }
    },
    writing_list_evaluation_events: ({ evaluationId, afterSequence = 0 }) => clone((ownOf(state.writing.events, evaluationId) || []).filter((event) => event.sequence > Number(afterSequence))),
    writing_cancel_evaluation: ({ evaluationId }) => {
      ;(ownOf(state.writing.timers, evaluationId) || []).forEach((timer) => clearTimeout(timer))
      for (const evaluation of Object.values(state.writing.evaluations)) {
        if (evaluation.id === evaluationId && evaluation.status === 'running') evaluation.status = 'cancelled'
      }
      return true
    },
    writing_get_evaluation: ({ attemptId }) => {
      const live = ownOf(state.writing.evaluations, attemptId)
      if (live) return clone(live)
      const detail = ownOf(state.history.details, attemptId)
      return detail?.evaluation ? clone({ ...detail.evaluation, attemptId }) : null
    },
    writing_generate_lexical: ({ attemptId, force }) => {
      const detail = ownOf(state.history.details, attemptId)
      const evaluation = detail?.evaluation
      if (!evaluation?.score) throw fail('writing.error', '词汇分析需要已完成的写作评测。')
      if (!force && evaluation.lexical) return clone(evaluation.lexical)
      const generated = attemptId.startsWith('writing-review-')
        ? buildWritingReviewFixture(detail.attempt.taskType === 'task1'
            ? 'writing-review-task1-facts' : 'writing-review-task2').evaluation.lexical
        : mockWritingReviewFields(detail.attempt.contentText).lexical
      const lexical = detail.evaluationProvider === 'deterministic'
        ? {
            ...generated,
            source: 'bank_only',
            synonyms: generated.synonyms.filter(entry => entry.origin === 'bank'),
            upgrades: [],
            topics: generated.topics.filter(group => group.key === 'data_description')
          }
        : generated
      evaluation.lexical = lexical
      const missing = evaluation.degradation?.missing
      if (Array.isArray(missing) && missing.includes('lexical')) {
        evaluation.degradation.missing = missing.filter(key => key !== 'lexical')
        if (!evaluation.degradation.missing.length) delete evaluation.degradation
      }
      return clone(lexical)
    },
    list_settings: ({ namespace, keys }) => {
      if (keys != null && (namespace !== 'frontend-preferences' || !Array.isArray(keys) || keys.length > 64
        || keys.some(key => typeof key !== 'string' || !key.trim() || [...key].length > 200))) {
        throw fail('settings.invalid_keys', 'Invalid frontend preference keys', 'invalid_input')
      }
      return clone(state.settings.filter(row => (!namespace || row.namespace === namespace)
        && row.namespace !== 'idictation.reading.pending' && (!keys || keys.includes(row.key))))
    },
    upsert_setting: ({ cmd }) => {
      const entry = { namespace: cmd.namespace, key: cmd.key, value: cmd.value, updatedAt: new Date().toISOString() }
      const index = state.settings.findIndex((row) => row.namespace === cmd.namespace && row.key === cmd.key)
      if (index >= 0) state.settings[index] = entry
      else state.settings.push(entry)
      return clone(entry)
    },
    save_model_temperatures: ({ cmd }) => {
      const entries = Object.entries(cmd)
      const reset = entries.every(([, value]) => value === null)
      const valid = ([key, value]) => key === 'temperature_mode'
        ? reset || ['precise', 'balanced', 'creative', 'custom'].includes(value)
        : ['temperature_task1', 'temperature_task2'].includes(key)
          && (reset || (Number.isFinite(value) && value >= 0 && value <= 2))
      if (!entries.length || !entries.every(valid)) throw fail('settings.invalid_temperature', 'Invalid model temperatures', 'invalid_input')
      const updatedAt = new Date().toISOString()
      const rows = state.settings.filter(row => row.namespace !== 'app' || !Object.hasOwn(cmd, row.key))
      state.settings = rows.concat(entries.map(([key, value]) => ({ namespace: 'app', key, value, updatedAt })))
      return true
    },
    soul_get: () => clone({ profile: soul.profile, revisions: soul.revisions.slice(0, 8) }),
    soul_update: ({ fields }) => {
      if (!fields || typeof fields !== 'object' || Array.isArray(fields)) {
        throw fail('soul.invalid_fields', 'Soul fields must be an object')
      }
      const entries = Object.entries(fields)
      const isEmpty = (v) => v == null || v === ''
      const sameValue = (a, b) => a === b || (isEmpty(a) && isEmpty(b))
      // Rust writes all fields in one transaction: validate everything first.
      for (const [key, value] of entries) validateSoulField(key, value)
      for (const [key, value] of entries) {
        const before = soul.profile[key] ?? null
        if (sameValue(before, value)) continue
        if (isEmpty(value)) delete soul.profile[key]
        else soul.profile[key] = value
        soul.revisions.unshift({
          id: idFrom('soul'), key, before, after: value, actor: 'user', evidenceIds: [],
          reason: '用户编辑', runId: null, createdAt: new Date().toISOString(), revertsId: null,
        })
      }
      if (soul.revisions.length > 8) {
        const kept = new Set(soul.revisions.slice(0, 8).map((row) => row.id))
        soul.revisions = soul.revisions.slice(0, 8).map((row) => ({
          ...row,
          revertsId: row.revertsId && kept.has(row.revertsId) ? row.revertsId : null,
        }))
      }
      return clone({ profile: soul.profile, revisions: soul.revisions })
    },
    soul_undo: ({ revisionId }) => {
      const revision = soul.revisions.find((row) => row.id === revisionId && row.actor === 'model'
        && !soul.revisions.some((other) => other.revertsId === revisionId))
      if (!revision) throw fail('soul.not_found', '没有找到可撤销的修改。')
      if ((soul.profile[revision.key] ?? null) !== revision.after) {
        throw fail('soul.conflict', '字段后来已修改，不能覆盖；请手动编辑。')
      }
      if (revision.before == null) delete soul.profile[revision.key]
      else soul.profile[revision.key] = revision.before
      soul.revisions.unshift({
        id: idFrom('soul'), key: revision.key, before: revision.after, after: revision.before,
        actor: 'undo', evidenceIds: [], reason: '撤销模型修改', runId: null,
        createdAt: new Date().toISOString(), revertsId: revisionId,
      })
      if (soul.revisions.length > 8) {
        const kept = new Set(soul.revisions.slice(0, 8).map((row) => row.id))
        soul.revisions = soul.revisions.slice(0, 8).map((row) => ({
          ...row,
          revertsId: row.revertsId && kept.has(row.revertsId) ? row.revertsId : null,
        }))
      }
      return clone({ profile: soul.profile, revisions: soul.revisions })
    },
    soul_restore: ({ revisionId, target }) => {
      if (target !== 'before' && target !== 'after') {
        throw fail('soul.invalid_target', `invalid restore target: ${target}`)
      }
      const revision = soul.revisions.find((row) => row.id === revisionId)
      if (!revision) throw fail('soul.not_found', '没有找到可回溯的记录。')
      const desired = target === 'before' ? revision.before : revision.after
      validateSoulField(revision.key, desired ?? null)
      const before = soul.profile[revision.key] ?? null
      const isEmpty = (v) => v == null || v === ''
      if (!(before === desired || (isEmpty(before) && isEmpty(desired)))) {
        if (isEmpty(desired)) delete soul.profile[revision.key]
        else soul.profile[revision.key] = desired
        soul.revisions.unshift({
          id: idFrom('soul'),
          key: revision.key,
          before,
          after: desired,
          actor: 'undo',
          evidenceIds: [],
          reason: target === 'before' ? '回溯到修改前' : '回溯到此版本',
          runId: null,
          createdAt: new Date().toISOString(),
          revertsId: target === 'before' ? revisionId : null,
        })
        if (soul.revisions.length > 8) {
          const kept = new Set(soul.revisions.slice(0, 8).map((row) => row.id))
          soul.revisions = soul.revisions.slice(0, 8).map((row) => ({
            ...row,
            revertsId: row.revertsId && kept.has(row.revertsId) ? row.revertsId : null,
          }))
        }
      }
      return clone({ profile: soul.profile, revisions: soul.revisions })
    },
    soul_delete_revision: ({ revisionId } = {}) => {
      const id = typeof revisionId === 'string' ? revisionId.trim() : ''
      if (id) {
        const next = soul.revisions.filter((row) => row.id !== id)
        if (next.length === soul.revisions.length) {
          throw fail('soul.not_found', '没有找到要删除的记录。')
        }
        soul.revisions = next.map((row) => ({
          ...row,
          revertsId: row.revertsId === id ? null : row.revertsId,
        }))
      } else {
        soul.revisions = []
      }
      return clone({ profile: soul.profile, revisions: soul.revisions })
    },
    set_secret: ({ cmd }) => {
      const ref = { name: cmd.name, refId: idFrom('secret'), updatedAt: new Date().toISOString() }
      state.secretRefs = [...state.secretRefs.filter((row) => row.name !== cmd.name), ref]
      return clone(ref)
    },
    list_secret_refs: () => clone(state.secretRefs),
    ai_list_configs: () => clone(state.aiConfigs),
    ai_upsert_config: ({ cmd }) => {
      const now = cmd.id ? state.aiConfigs.find((row) => row.id === cmd.id) : null
      const row = now || { id: idFrom('ai-cfg'), isDefault: state.aiConfigs.length === 0, hasSecret: false }
      Object.assign(row, {
        configName: cmd.configName, provider: cmd.provider, baseUrl: cmd.baseUrl || '', defaultModel: cmd.defaultModel,
        protocol: cmd.protocol ?? 'chat', credential: cmd.credential ?? { kind: 'api_key' },
        isEnabled: cmd.isEnabled !== false, hasSecret: row.hasSecret || Boolean(cmd.apiKey),
      })
      if (!now) state.aiConfigs.push(row)
      return clone(row)
    },
    ai_delete_config: ({ id }) => {
      state.aiConfigs = state.aiConfigs.filter((row) => row.id !== id)
      return true
    },
    ai_set_default_config: ({ id }) => {
      state.aiConfigs = state.aiConfigs.map((row) => ({ ...row, isDefault: row.id === id }))
      return clone(state.aiConfigs.find((row) => row.id === id) || null)
    },
    ai_test_provider: ({ configId }) => ({ ok: true, configId, latencyMs: 420, message: 'dev-mock: provider reachable' }),

    ai_sub_list_plugins: () => [{
      ...SUBSCRIPTION_PLUGIN,
      risk_confirmed: state.subscriptions.riskConfirmed || state.subscriptions.scenario === 'relogin_refresh_failure'
    }],
    ai_sub_begin_login: async ({ pluginId, method, riskConfirmed, accountId }) => {
      const store = state.subscriptions
      if (pluginId !== SUBSCRIPTION_PLUGIN.id || (!store.riskConfirmed && !riskConfirmed)) {
        throw subscriptionFailure('login_failed', '请先确认实验性登录的风险')
      }
      if (store.scenario === 'relogin_refresh_failure') {
        if (accountId !== store.accounts[0]?.id) {
          throw subscriptionFailure('login_failed', '请使用所选 ChatGPT 账号重新登录')
        }
        await new Promise((resolve) => setTimeout(resolve, 750))
      }
      store.riskConfirmed = true
      const device = method === 'device_code'
      const ticket = {
        id: idFrom('mock-login'),
        url: device ? 'https://auth.openai.com/codex/device' : 'https://auth.openai.com/oauth/authorize?mock=1',
        user_code: device ? 'DEMO-7419' : null,
        callback_blocked: !device && (store.scenario === 'paste' || (
          store.scenario === 'quick_cancel' && Object.values(store.tickets).some((login) => login.status === 'waiting')
        )) ? 'busy' : null,
        expires_at: Math.floor(Date.now() / 1000) + (device ? 900 : 600),
      }
      store.tickets[ticket.id] = { ticket, status: 'waiting', polls: 0, accountId }
      return clone(ticket)
    },
    ai_sub_login_status: ({ ticket, openVerification }) => {
      const store = state.subscriptions
      const login = mockLogin(store, ticket)
      if (login.status === 'waiting' && !openVerification && !login.ticket.callback_blocked) {
        login.polls += 1
        if (login.polls >= (store.scenario === 'slow' ? 40 : 3)) {
          login.status = store.scenario === 'login_failed' ? 'failed' : 'done'
        }
      }
      const result = { status: login.status }
      if (login.status === 'done') {
        result.account = login.accountId == null
          ? mockSubscriptionAccount(state)
          : store.accounts.find((account) => account.id === login.accountId)
        if (!result.account) {
          login.status = 'failed'
          login.error = subscriptionFailure('login_failed', '账号已退出，请重新发起登录').envelope
          return { status: login.status, error: login.error }
        }
        result.account.status = 'active'
        if (store.scenario === 'relogin_refresh_failure') {
          store.failNextAccountList = true
        }
      }
      if (login.status === 'failed') result.error = login.error ?? subscriptionFailure('login_failed', '授权服务器拒绝了登录请求').envelope
      return clone(result)
    },
    ai_sub_submit_callback: ({ ticket, url }) => {
      const login = mockLogin(state.subscriptions, ticket)
      if (!String(url).startsWith('http://localhost:1455/auth/callback?')) {
        throw subscriptionFailure('login_failed', '回调地址无效')
      }
      login.status = 'done'
      return null
    },
    ai_sub_cancel_login: async ({ ticket }) => {
      const store = state.subscriptions
      if (['quick_cancel', 'relogin_refresh_failure'].includes(store.scenario)) {
        await new Promise((resolve) => setTimeout(resolve, 750))
      }
      const login = ownOf(store.tickets, ticket)
      if (login?.status === 'waiting') login.status = 'canceled'
      return null
    },
    ai_sub_list_accounts: () => {
      const store = state.subscriptions
      if (store.failNextAccountList) {
        store.failNextAccountList = false
        throw subscriptionFailure('account_unavailable', '无法读取订阅账号')
      }
      if (!store.seeded && store.scenario === 'relogin_refresh_failure') {
        store.riskConfirmed = true
        mockSubscriptionAccount(state, 'needs_relogin')
      }
      if (!store.seeded && ['needs_relogin', 'quota_exhausted', 'backend_rejected'].includes(store.scenario)) {
        mockSubscriptionAccount(state, store.scenario === 'needs_relogin' ? 'needs_relogin' : 'active')
      }
      store.seeded = true
      return clone(store.accounts)
    },
    ai_sub_remove_account: ({ accountId }) => {
      state.subscriptions.accounts = state.subscriptions.accounts.filter((account) => account.id !== accountId)
      state.aiConfigs = state.aiConfigs.filter((config) => config.id !== accountId)
      return true
    },
    ai_sub_list_models: ({ accountId }) => {
      if (!state.subscriptions.accounts.some((account) => account.id === accountId)) {
        throw subscriptionFailure('needs_relogin', '订阅账号不可用，请重新登录')
      }
      return [
        { id: 'gpt-5.4', display_name: 'GPT-5.4', context_window: 272000 },
        { id: 'gpt-5.3-codex', display_name: 'GPT-5.3-Codex', context_window: 272000 },
      ]
    },
    ai_sub_test: ({ accountId }) => {
      const store = state.subscriptions
      if (!store.accounts.some((account) => account.id === accountId && account.status !== 'needs_relogin')) {
        throw subscriptionFailure('needs_relogin', '订阅需要重新登录')
      }
      if (store.scenario === 'quota_exhausted') throw subscriptionFailure('quota_exhausted', 'ChatGPT 额度已用完，约 2 分钟后重置')
      if (store.scenario === 'backend_rejected') throw subscriptionFailure('backend_rejected', '订阅后端拒绝了请求')
      return { provider: SUBSCRIPTION_PLUGIN.id, model: 'gpt-5.4', reachable: true, authenticated: true, latencyMs: 42 }
    },
    create_backup: ({ appVersion }) => {
      const createdAt = new Date().toISOString()
      const name = `ielts-evo-backup-${createdAt.slice(0, 10)}.json`
      const manifest = {
        schemaVersion: 1,
        databaseSchemaVersion: 2,
        createdAt,
        appVersion: appVersion || APP_INFO.version,
        includesSecrets: false,
        attemptCount: state.history.items.length,
        settingsCount: state.settings.length,
        secretRefCount: state.secretRefs.length,
        tableCount: 12,
        rowCount: 1280,
        checksumSha256: '3f9c2a7e1b4d8f60a5c3e9d2b71f04a8c6e5d3b2a1f0e9d8c7b6a5948372615e',
      }
      state.backups = [{ name, source: 'export', grantId: `grant-${name}`, displayPath: `C:/atlas/backups/${name}`, createdAt, modifiedAt: createdAt, sizeBytes: 2_516_480 }, ...state.backups]
      return { path: `C:/atlas/backups/${name}`, manifest }
    },
    create_restore_point: () => {
      const createdAt = new Date().toISOString()
      const name = `pre-manual-${Date.now()}.db`
      const point = { name, source: 'manual', grantId: `grant-${name}`, createdAt, sizeBytes: 2516480 }
      let manual = 0
      state.backups = [point, ...state.backups].filter(item => item.source !== 'manual' || ++manual <= 3)
      return null
    },
    list_backups: () => clone(state.backups),
    pick_backup_import_path: () => null,
    // Same camelCase shape as src-tauri/src/app/backup_safety.rs BackupStatus.
    backup_status_get: () => backupStatus(),
    storage_usage_get: () => {
      const scopes = ['reading', 'writing', 'listening', 'vocabulary', 'all']
        .map(key => [key, clearableIds(state, key === 'all' ? null : key)])
      return {
        ...storage,
        history: Object.fromEntries(scopes.map(([key, ids]) => [key, ids.length])),
        historyVersions: Object.fromEntries(scopes.map(([key, ids]) => [key, JSON.stringify(ids)]))
      }
    },
    storage_compact: () => false,
    storage_cleanup: ({ scope, confirmed }) => {
      if (!confirmed) throw new Error('Confirmation required')
      if (scope === 'wal') storage.wal = 0
      return true
    },
    backup_mirror_dir_pick: () => { mirrorDir = 'C:/atlas/mirror'; return backupStatus() },
    backup_mirror_dir_set: ({ path }) => { mirrorDir = path || null; return backupStatus() },
    import_backup_path: ({ grantId, dryRun, restorePlanId, atlasPlanId }) => {
      const plan = restorePlans.get(grantId)
      restorePlans.delete(grantId)
      const point = state.backups.find(entry => entry.grantId === grantId)
      if (!point) throw fail('backup.path_grant', 'Backup grant unavailable')
      const version = JSON.stringify([point, state.history.items, state.settings])
      if (dryRun) {
        restorePlans.set(grantId, { id: idFrom('restore'), version })
      } else if (!plan || plan.id !== restorePlanId || plan.version !== version || atlasPlanId) {
        throw fail('backup.preview_changed', 'Preview the backup again')
      }
      return {
        dryRun, ok: true,
        ...(dryRun ? { restorePlanId: restorePlans.get(grantId).id } : {}),
        attemptImported: 0,
        settingsImported: 0,
        secretRefsImported: 0,
        delta: { current: { attempts: 0, essays: 0, coachMessages: 0, memories: 0 }, incoming: { attempts: 0, essays: 0, coachMessages: 0, memories: 0 } },
        errors: [],
        warnings: []
      }
    },
    get_app_info: () => clone(APP_INFO),
    // An unsigned dev build has no cached manifest, installer or active transfer.
    install_update: () => rejectBare('此构建未配置签名更新通道。'),
    pause_update_download: () => bare(null),
    restart_after_update: () => rejectBare('请先下载并验证更新。'),
    ota_check: () => bare({
      configured: false, currentVersion: APP_INFO.version, app: null, preparedVersion: null,
      notes: null, downloadPages: [], content: [], source: null, message: '此构建未配置签名更新通道。'
    }),
    ota_install_content: () => rejectBare('请先检查更新。'),
    ota_content_control: () => bare(false),
    ota_open_download_page: () => rejectBare('请先检查更新。'),
    cognitive_runtime_status: () => ({ status: 'stopped' }),
    cognitive_runtime_health: () => ({ status: 'stopped', healthy: false }),
    cognitive_runtime_cancel: () => null,
    cognitive_runtime_restart: () => null,
    timer_read: ({ timer, nowMs }) => {
      const elapsedSeconds = Math.floor(mockTimerElapsedMs(timer, nowMs) / 1000)
      return {
        elapsedSeconds,
        shouldAutoSubmit: timer.mode === 'countdown' && timer.limitSeconds != null && elapsedSeconds >= timer.limitSeconds
      }
    },
    agent_get_workspace: () => ({ threads: [], runs: [], approvals: [], studyPlanId: notebook.plan.plan.id }),
    agent_run: ({ request }) => ({ runId: request?.runId || idFrom('run'), status: 'completed' }),
    agent_run_attempt_review: ({ request }) => ({ runId: idFrom('run'), attemptId: request?.attemptId, status: 'completed' }),
    agent_get_run: ({ runId }) => ({ runId, status: 'completed', steps: [], output: null }),
    agent_cancel_run: ({ runId }) => ({ runId, status: 'cancelled' }),
    device_sync: createDeviceSync(host.syncScene),
    study_plan_run: () => ({ planId: notebook.plan.plan.id, status: 'completed' }),
    checklist: checklist.run,
    day_moods: dayMoods.read,
    day_mood_set: dayMoods.set,
    review_queue: reviewQueue.read,
    review_rate: reviewQueue.rate,
    study_plan_get_latest: () => clone(notebook.plan),
    study_plan_list_items: () => clone(notebook.plan.items),
    study_plan_mark_done: ({ itemId }) => {
      const row = notebook.plan.items.find((item) => item.id === itemId)
      if (row) row.done = true
      return true
    },
    agent_thread_create: ({ title }) => ({ id: idFrom('thread'), title: title || 'New thread', archived: false, createdAt: new Date().toISOString() }),
    agent_thread_list: () => [],
    agent_thread_list_messages: () => [],
    agent_thread_append_message: ({ threadId, text }) => ({ id: idFrom('msg'), threadId, role: 'user', text, createdAt: new Date().toISOString() }),
    agent_thread_archive: () => true,
    agent_approval_list: () => [],
    agent_approval_decide: () => true,
    memory_context_preview: () => ({ items: [], tokenBudget: 0 }),
    memory_catalog_list: ({ input = {} }) => ({ userId: 'local', entries: clone(notebook.catalog), truncated: false, includeArchived: Boolean(input.includeArchived) }),
    memory_list_explicit_preferences: () => clone(preferences),
    memory_put_explicit_preference: ({ input }) => {
      const row = { userId: 'local', preferenceKey: input.preferenceKey, scope: input.scope || 'global', value: input.value,
        status: 'active', source: 'user', updatedAt: new Date().toISOString() }
      const index = preferences.findIndex((entry) => entry.preferenceKey === row.preferenceKey && entry.scope === row.scope)
      if (index < 0) preferences.push(row); else preferences[index] = row
      return clone(row)
    },
    memory_delete_explicit_preference: ({ input }) => {
      const index = preferences.findIndex((row) => row.preferenceKey === input.preferenceKey && row.scope === (input.scope || 'global'))
      if (index < 0) return false
      preferences.splice(index, 1)
      return true
    },
    memory_archive: ({ input }) => ({ memoryId: input?.memoryId || null, status: 'archived' }),
    memory_forget: ({ input }) => {
      const memory = notebook.catalog.find(row => row.id === input?.memoryId)
      if (memory && memory.version === input.expectedVersion) memory.status = 'deleted'
      return { memoryId: input?.memoryId || null, status: 'forgotten' }
    },
    memory_record_feedback: ({ memoryId, feedbackKind, correction }) => {
      if (correction) {
        const memory = notebook.catalog.find(row => row.id === memoryId)
        if (!memory || memory.version !== correction.expectedVersion || memory.status !== 'active') {
          throw fail('memory.correction_invalid', '这条记忆已变化，请刷新后再试。')
        }
        preferences.push({ userId: 'local', preferenceKey: `user_note.${idFrom('correction')}`,
          scope: memory.scope || 'global', value: correction.text.trim(), status: 'active',
          source: 'user', updatedAt: new Date().toISOString() })
        memory.status = 'archived'
      }
      return { memoryId, feedbackKind, recorded: true }
    },
    coach_record_feedback: ({ command }) => {
      const verdicts = ['thumbs_up', 'thumbs_down', 'incorrect']
      const existing = coachFeedback.find(({ record }) => record.coachMessageId === command.coachMessageId
        && (record.feedbackKind === command.feedbackKind || verdicts.includes(record.feedbackKind) && verdicts.includes(command.feedbackKind)))
      if (existing) return clone(existing.record)
      const record = { id: idFrom('feedback'), userId: command.userId || 'local', coachMessageId: command.coachMessageId,
        feedbackKind: command.feedbackKind, payload: command.payload || null, createdAt: new Date().toISOString() }
      coachFeedback.push({ threadId: coachThreadId, record })
      return clone(record)
    },
    coach_list_feedback: ({ threadId }) => clone(coachFeedback.filter((row) => row.threadId === threadId).map((row) => row.record)),
    // Preference cards: confirm writes one user_explicit preference (idempotent per message and note) and the
    // decision sticks; dismiss only records the decision and cannot undo a confirmed card.
    coach_notebook_preference_queue: ({ action }) => {
      if (action.kind === 'enable') state.notebookAutoSave = action.enabled
      return { enabled: state.notebookAutoSave ?? true, cards: [] }
    },
    coach_confirm_memory_card: ({ messageId, noteIndex, text }) => {
      const clean = String(text ?? '').split(/\s+/).filter(Boolean).join(' ')
      if (!clean) throw fail('memory_card.invalid_text', '请先写下要记住的偏好。')
      if (Array.from(clean).length > 300) throw fail('memory_card.invalid_text', '这条偏好太长了，请控制在 300 个字以内。')
      // Sentinels for the refusals a screenshot or a manual run needs to see.
      if (clean.includes('【重复】')) throw fail('memory_card.rejected', '这条偏好已经记过。')
      if (clean.includes('【失败】')) throw fail('memory_card.persistence_failed', '保存失败，请重试。')
      const key = `${messageId}:${noteIndex}`
      const card = ownOf(memoryCards, key) || {}
      if (!card.memoryId) {
        card.memoryId = idFrom('mem')
        const at = new Date().toISOString()
        notebook.catalog.unshift({ id: card.memoryId, canonicalKey: `preference.reading.card_${notebook.catalog.length}`, statement: clean,
          sourceClass: 'user_explicit', namespace: 'preference', status: 'active', version: 1, scope: 'activity:reading', confidenceBand: 'high',
          supportCount: 1, contradictionCount: 0, firstSeen: at, evidenceObservationIds: [], lastSeen: at })
      }
      memoryCards[key] = { ...card, state: 'confirmed' }
      return { memoryId: card.memoryId }
    },
    coach_dismiss_memory_card: ({ messageId, noteIndex }) => {
      const key = `${messageId}:${noteIndex}`
      const card = ownOf(memoryCards, key) || {}
      if (card.state === 'confirmed') throw fail('memory_card.already_confirmed', '这条偏好已经记住了。要改动它，请到记忆中心操作。')
      memoryCards[key] = { ...card, state: 'dismissed' }
      return null
    },
    coach_record_reask_link: () => null,
    coach_ensure_thread: ({ cmd }) => {
      coachThreadId = `coach-${cmd?.attemptId || 'thread'}`
      return { id: coachThreadId, attemptId: cmd?.attemptId || null, status: 'open' }
    },
    // Empty unless the page opts in with ?mockCoach=... (see coach-scenarios.js).
    coach_list_messages: ({ threadId, afterSequence }) => coachScenarioMessages(
      host.coachScenario, threadId, afterSequence, (messageId, noteIndex) => ownOf(memoryCards, `${messageId}:${noteIndex}`)?.state
    ),
    // With ?mockCoach=... a question gets the canned answer (its messages come from coach_list_messages).
    // The user message echoes the display text (`cmd.content`); `taskInstructions` and
    // `isolated` ride in `cmd.questionContext` and are never stored, as in the host.
    coach_run: ({ cmd = {} } = {}) => (host.coachScenario
      ? { status: 'completed', userMessage: { id: 'mock-coach-u-run', role: 'user', content: String(cmd.content || '') }, assistantMessage: { id: 'mock-coach-a1', role: 'assistant', content: '（模拟回答）' }, messages: [] }
      : { status: 'completed', messages: [] }),
    journal_get_daily: ({ query = {} }) => clone(ownOf(notebook.journals, query.journalDate) || {
      id: `journal-${query.journalDate}`, userId: 'local', journalDate: query.journalDate, version: 1, status: 'published',
      facts: { journalDate: query.journalDate, timeSpentMs: 0, writingEvalSummary: { completed: 0, degraded: 0, averageBand: null }, skillDeltas: [], memoryChanges: ZERO_MEMORY_CHANGES, coachFeedbackCount: 0, coachReaskCount: 0, sourceHash: 'mock', todayObservationIds: [], memoryEvents: [] },
      sourceHash: 'mock', renderedMarkdown: null, supersededBy: null, createdAt: new Date().toISOString(), updatedAt: new Date().toISOString(),
    }),
    dream_run_daily: () => ({ status: 'completed', journalDate: dateOf(new Date().toISOString()) }),
    background_job_status: () => notebook.dayList.map((day) => ({
      id: `job-${day}`, jobKind: 'daily_journal', userId: 'local', status: 'completed', priority: 0,
      scheduledAt: `${day}T00:00:00Z`, lockedAt: null, heartbeatAt: null, attempts: 1, maxAttempts: 3,
      dedupeKey: `daily_journal:local:${day}`, lastError: null, createdAt: `${day}T00:00:00Z`, updatedAt: `${day}T00:00:00Z`,
    })),
    weekly_report_current: () => clone(reports.current),
    weekly_report_list: ({ limit = 8, offset = 0 } = {}) => clone(reports.list.slice(offset, offset + Math.max(1, Math.min(limit, 52)))),
    learner_model_get_state: () => ({ states: clone(notebook.states) }),
    learner_model_get_review_needs: () => ({ needs: clone(notebook.needs) }),
    learner_model_rebuild: () => ({ status: 'completed' }),
    learner_model_verify: () => ({ status: 'verified' }),
    learning_compare_attempts: ({ query }) => ({ assetId: query?.assetId || null, comparisons: [], gapHours: query?.minimumGapHours ?? 12 }),
    learning_observations_get_by_ids: ({ ids = [] }) => ({
      schemaVersion: 1, projectorKey: 'learning_observations', projectorVersion: 1, generatedAt: '2026-10-02T23:00:00Z', freshness: 'fresh', missingIds: [],
      observations: ids.map((id) => ({
        id, userId: 'local', observationType: 'question_outcome', namespace: 'reading', scopeKind: 'skill', scopeKey: 'reading.tfng',
        polarity: null, valueNum: null, valueText: '第 9 题改答后仍错误：原文没有提到价格变化。', payload: {}, confidence: 0.8, evidenceStrength: 0.7,
        observedAt: '2026-10-02', projectorKey: 'learning_observations', projectorVersion: 1, sourceFingerprint: `fp-${id}`,
        sensitivity: 'normal', trust: 'deterministic_projection', evidence: [{ eventId: `ev-${id}`, evidenceRole: 'support', ordinal: 0 }],
      })),
    }),
    learning_events_get_evidence_by_ids: ({ ids = [] }) => ({
      schemaVersion: 1, missingIds: [],
      events: ids.map((id) => ({
        id: `ev-${id}`, userId: 'local', activity: 'reading', assetId: 'p1-high-01', attemptId: 'attempt-9', questionId: 'q9',
        skillKey: 'reading.tfng', eventType: 'reading_question_outcome', sourceKind: 'attempt', sourceId: 'attempt-9',
        occurredAt: '2026-10-02', payload: {}, schemaVersion: 1, sensitivity: 'normal', trust: 'canonical_learning_truth',
      })),
    }),
    learning_events_rebuild: () => null,
    learning_events_verify: () => ({ status: 'verified' }),
    learning_observations_rebuild: () => null,
    learning_observations_verify: () => ({ status: 'verified' }),
    annotation_upsert: ({ cmd }) => ({ id: cmd?.id || idFrom('ann'), ...cmd, createdAt: new Date().toISOString() }),
    annotation_list: () => [],
    annotation_delete: () => true,
    annotation_revalidate: () => [],
    dictionary_lookup: ({ term }) => ({ term, phonetic: null, definitions: [{ partOfSpeech: 'n.', meaning: `${term}（dev-mock 释义）` }] }),
    vocab_record_listening_spelling: ({ attemptId, entries = [] }) => {
      if (state.settings.some(row => row.namespace === 'vocabulary-spelling-attempts' && row.key === attemptId)) return bare(0)
      const attempt = state.history.details[attemptId]?.attempt
      if (attempt?.activity !== 'listening' || attempt.status !== 'completed') {
        throw fail('vocab.spelling', '需要已完成的听力记录', 'invalid_input')
      }
      const wrong = new Set(attempt.answers.filter(row => row.isCorrect === false).map(row => row.questionId))
      for (const entry of entries) {
        if (!entry.term?.trim() || !wrong.delete(entry.questionId)) throw fail('vocab.spelling', '无效的听力错词', 'invalid_input')
      }
      const now = new Date().toISOString()
      for (const entry of entries) {
        const normalizedTerm = entry.term.trim().toLowerCase()
        const prior = [...vocabulary.values()].find(item => item.normalizedTerm === normalizedTerm)
        const id = prior?.id || idFrom('vocab')
        const tags = new Set([...(prior?.tags || []), 'listening-spelling'])
        if ([1, 4].includes(entry.section)) tags.add(`listening-spelling-p${entry.section}`)
        vocabulary.set(id, { ...prior, id, term: prior?.term || entry.term, normalizedTerm, tags: [...tags],
          sourceAssetId: prior?.sourceAssetId || attempt.assetId, sourceAttemptId: prior?.sourceAttemptId || attemptId,
          createdAt: prior?.createdAt || now, updatedAt: now })
        const index = state.settings.findIndex(row => row.namespace === 'vocabulary-spelling' && row.key === id)
        const old = state.settings[index]?.value || {}
        const latest = { entry, assetId: attempt.assetId, attemptId, submittedAt: attempt.submittedAt }
        const value = { count: (old.count || 0) + 1, p1: (old.p1 || 0) + Number(entry.section === 1),
          p4: (old.p4 || 0) + Number(entry.section === 4), last: entry, assetId: attempt.assetId, attemptId,
          submittedAt: attempt.submittedAt, lastP1: entry.section === 1 ? latest : old.lastP1,
          lastP4: entry.section === 4 ? latest : old.lastP4 }
        const record = { namespace: 'vocabulary-spelling', key: id, updatedAt: now, value }
        if (index < 0) state.settings.push(record)
        else state.settings[index] = record
      }
      if (entries.length) state.settings.push({ namespace: 'vocabulary-spelling-attempts', key: attemptId,
        updatedAt: now, value: entries.length })
      return bare(entries.length)
    },
    vocab_restore_progress: function restoreProgress({ progress, merge = false, updateExisting = false, validateOnly = false }) {
      const { listId, words, config, name } = progress || {}
      const tags = {
        default: 'ielts-core', 'spelling-errors-p1': 'listening-spelling-p1',
        'spelling-errors-p4': 'listening-spelling-p4',
        'spelling-errors-master': 'listening-spelling', custom: 'custom',
        'reading-highlights': 'reading', listening: 'listening'
      }
      const tag = Object.hasOwn(tags, listId) ? tags[listId] : null
      const named = /^list:[a-z0-9_-]+$/i.test(listId || '')
      if ((!tag && !named) || !Array.isArray(words) || !config || !progress.version ||
          !['progress', 'progress-backup'].includes(progress.type)) throw fail('vocab.progress', '进度备份无效', 'invalid_input')
      const preview = new Set()
      for (const word of words) {
        const key = word?.word?.trim().toLowerCase()
        if (!key || !word.meaning?.trim() || preview.has(key)) throw fail('vocab.progress', '备份包含无效或重复单词', 'invalid_input')
        for (const date of [word.lastReviewed, word.nextReview]) {
          if (date && !Number.isFinite(new Date(date).getTime())) throw fail('vocab.progress', '备份日期无效', 'invalid_input')
        }
        preview.add(key)
      }
      if (validateOnly) return
      const preserveMembership = merge && !progress.cleared && (!updateExisting || listId === 'default')
      const setting = (namespace, key) => state.settings.find(row => row.namespace === namespace && row.key === key)?.value
      const put = (namespace, key, value) => {
        const idx = state.settings.findIndex(row => row.namespace === namespace && row.key === key)
        const entry = { namespace, key, value, updatedAt: new Date().toISOString() }
        if (idx < 0) state.settings.push(entry)
        else state.settings[idx] = entry
      }
      const preference = key => setting('frontend-preferences', key)
      if (!preserveMembership) {
        dropListEntries(state.vocabLists.metadata, listId)
      }
      const known = new Map()
      for (const item of vocabulary.values()) {
        known.set(item.normalizedTerm, item)
        if (tag && !preserveMembership && item.tags?.includes(tag)) {
          const fields = {
            'spelling-errors-p1': ['p1', 'lastP1'], 'spelling-errors-p4': ['p4', 'lastP4'],
            'spelling-errors-master': ['count', 'last']
          }[listId]
          const spelling = setting('vocabulary-spelling', item.id)
          if (fields && spelling) {
            const retained = { ...spelling }
            for (const field of fields) delete retained[field]
            put('vocabulary-spelling', item.id, retained)
          }
          item.tags = item.tags.filter(value => value !== tag)
        }
      }
      const existingList = preference('vocabulary-custom-lists')?.find(list => list.id === listId)
      const members = preserveMembership ? [...(existingList?.members || (tag ? [...known.values()].filter(item => item.tags?.includes(tag)).map(item => item.id) : []))] : []
      const memberSet = new Set(members)
      const notes = preserveMembership ? { ...preference('vocabulary-notes')?.[listId] } : {}
      const previousContent = setting('vocabulary-list-content', listId) || {}
      const content = preserveMembership ? { ...previousContent } : {}
      for (const word of words) {
        const term = word.word.trim()
        const normalizedTerm = term.toLowerCase()
        const prior = known.get(normalizedTerm)
        if (merge && !updateExisting && prior && memberSet.has(prior.id) && (listId !== 'default' || prior.review
          || content[prior.id] || notes[prior.id])) continue
        const item = { ...prior, id: prior?.id || idFrom('vocab'), term: prior?.term || term, normalizedTerm, definition: prior?.definition || word.meaning,
          phonetic: prior?.phonetic || word.phonetic, example: prior?.example || word.example,
          tags: [...new Set([...(prior?.tags || []), ...(tag ? [tag] : [])])] }
        vocabulary.set(item.id, item)
        const key = listKey(listId, item.id)
        const existingMember = memberSet.has(item.id)
        const phonetic = word.phonetic ?? previousContent[item.id]?.phonetic
        content[item.id] = { definition: word.meaning, ...(word.example && { example: word.example }),
          ...(phonetic != null && { phonetic }), ...(Number.isFinite(word.freq) && { freq: word.freq }) }
        const restored = restoredReview(word)
        if (restored && !(item.review?.lastReviewedAt >= restored.lastReviewedAt)) item.review = restored
        const metadata = Object.fromEntries(['freq', 'source', 'createdAt', 'examId', 'questionId', 'userInput', 'errorCount', 'spellingNote', 'reviewHistory']
          .filter(key => Object.hasOwn(word, key)).map(key => [key, word[key]]))
        if (Object.keys(metadata).length) state.vocabLists.metadata[key] = { listId, itemId: item.id, metadata }
        else if (updateExisting) delete state.vocabLists.metadata[key]
        if (updateExisting) delete notes[item.id]
        if (typeof word.note === 'string' && word.note.trim()) notes[item.id] = word.note.trim()
        if (!existingMember) members.push(item.id)
      }
      put('vocabulary-list-content', listId, content)
      put('vocabulary-list-order', listId, members)
      put('frontend-preferences', 'vocabulary-notes', { ...preference('vocabulary-notes'), [listId]: notes })
      if (named) {
        const lists = (preference('vocabulary-custom-lists') || []).filter(list => list.id !== listId)
        put('frontend-preferences', 'vocabulary-custom-lists', [...lists, { id: listId, title: (merge && !updateExisting && existingList?.title) || name || '已恢复的词表', members }])
      }
      const plan = { ...preference('vocabulary-study-plan') }
      const limit = (value, min, max, fallback) => Number.isFinite(value) ? Math.max(min, Math.min(max, Math.floor(value))) : fallback
      const restored = merge ? { newLimit: config.dailyNew, reviewLimit: config.reviewLimit,
        masteryCount: config.masteryCount, notify: config.notify, theme: config.theme } : {
        newLimit: limit(config.dailyNew, 0, 200, 20), reviewLimit: limit(config.reviewLimit, 1, 300, 100),
        masteryCount: limit(config.masteryCount, 1, 10, 4), notify: typeof config.notify === 'boolean' ? config.notify : true,
        theme: ['auto', 'light', 'dark'].includes(config.theme) ? config.theme : 'auto'
      }
      if (config.shortcuts && typeof config.shortcuts === 'object' && !Array.isArray(config.shortcuts)) restored.shortcuts = config.shortcuts
      for (const [key, value] of Object.entries(restored)) {
        if (value !== undefined && (!merge || updateExisting || !Object.hasOwn(plan, key))) plan[key] = value
      }
      const overrides = !merge && plan.lists && Object.hasOwn(plan.lists, listId) && plan.lists[listId]
      if (overrides) {
        plan.lists = { ...plan.lists, [listId]: { ...overrides,
          ...Object.fromEntries(Object.entries(restored).filter(([key]) => Object.hasOwn(overrides, key))) } }
      }
      put('frontend-preferences', 'vocabulary-study-plan', plan)
      if (!merge) put('frontend-preferences', 'vocabulary-active-list', listId)
      if (listId === 'default') state.coreVocabularyInitialized = true
      return bare(listId)
    },
    vocab_initialize_core: async () => {
      if (state.coreVocabularyInitialized) return bare(null)
      const words = await host.loadCoreVocabulary?.() || []
      const existing = new Map([...vocabulary.values()].map(item => [item.normalizedTerm, item]))
      const now = new Date().toISOString()
      words.forEach((row, index) => {
        const term = String(row.word || '').trim()
        if (!term) return
        const normalizedTerm = term.toLowerCase()
        const prior = existing.get(normalizedTerm)
        if (prior) {
          prior.tags = [...new Set([...(prior.tags || []), 'ielts-core'])]
          prior.phonetic ??= row.phonetic || null
          prior.example ??= row.example || null
          return
        }
        const entry = { id: `vocab-core-${String(index).padStart(5, '0')}`, term, normalizedTerm,
          definition: row.meaning, phonetic: row.phonetic || null, example: row.example || null,
          tags: ['ielts-core'], createdAt: now, updatedAt: now }
        vocabulary.set(entry.id, entry)
        existing.set(normalizedTerm, entry)
      })
      state.coreVocabularyInitialized = true
      return bare(null)
    },
    vocab_remove_list_items: ({ listId, itemId }) => {
      const lists = {
        'spelling-errors-p1': ['listening-spelling-p1', 'p1'],
        'spelling-errors-p4': ['listening-spelling-p4', 'p4'],
        'spelling-errors-master': ['listening-spelling', 'count'],
        'reading-highlights': ['reading']
      }
      const preference = state.settings.find(row =>
        row.namespace === 'frontend-preferences' && row.key === 'vocabulary-custom-lists')
      const named = listId.startsWith('list:') && Array.isArray(preference?.value)
        ? preference.value.find(list => list?.id === listId && Array.isArray(list.members))
        : null
      if (!named && !Object.hasOwn(lists, listId)) throw fail('vocab.scope', '此词表不可编辑', 'invalid_input')
      const [tag, spellingField] = lists[listId] || []
      const ids = new Set()
      if (named) {
        for (const id of named.members) {
          if (itemId == null || id === itemId) ids.add(id)
        }
        if (ids.size) {
          named.members = named.members.filter(id => !ids.has(id))
          preference.updatedAt = new Date().toISOString()
        }
      } else {
        for (const item of vocabulary.values()) {
          if ((!itemId || itemId === item.id) && item.tags?.includes(tag)) {
            item.tags = item.tags.filter(value => value !== tag)
            ids.add(item.id)
          }
        }
      }
      dropListEntries(state.vocabLists.metadata, listId, itemId == null ? null : ids)
      if (named) return bare(ids.size)
      for (const row of state.settings) {
        if (spellingField && row.namespace === 'vocabulary-spelling' && ids.has(row.key)) delete row.value[spellingField]
        if (row.key === listId && row.namespace === 'vocabulary-list-content' && row.value) {
          for (const id of ids) delete row.value[id]
        }
        if (row.key === listId && row.namespace === 'vocabulary-list-order' && Array.isArray(row.value)) {
          row.value = row.value.filter(id => !ids.has(id))
        }
        if (row.namespace !== 'frontend-preferences') continue
        if (row.key === 'vocabulary-notes' && row.value?.[listId]) {
          for (const id of ids) delete row.value[listId][id]
        }
        if (listId === 'reading-highlights' && row.key === 'reading-vocabulary-occurrences') {
          for (const [key, source] of Object.entries(row.value || {})) {
            if (!key.startsWith('["reading",')) continue
            const occurrences = source.occurrences || []
            const manual = source.manual || []
            const detached = [...occurrences.map(item => item.itemId), ...manual].filter(id => ids.has(id))
            if (detached.length) {
              source.occurrences = occurrences.filter(item => !ids.has(item.itemId))
              source.manual = manual.filter(id => !ids.has(id))
              source.excluded = [...new Set([...(source.excluded || []), ...detached])].sort()
            }
          }
        }
      }
      return bare(ids.size)
    },
    vocab_books: () => bare([]),
    vocab_book_units: () => bare([]),
    vocab_book_member_ids: () => bare([]),
    vocab_book_words: () => bare([]),
    vocab_expressions: ({ term, words }) => {
      const rows = [...vocabulary.values()].filter(item => item.definition).map(item => ({
        source: 'vocabulary', sourceId: item.id, title: 'Vocabulary', question: '',
        term: item.term, alternative: '', gloss: item.definition, core: false,
        category: '', frequency: '', difficulty: '', detail: null
      }))
      const sample = [
        ['supply', 'provide', '提供'], ['build', 'construct', '建造'],
        ['help', 'assist', '协助'], ['limit', 'restrict', '限制']
      ]
      for (const [from, alternative, gloss] of sample) {
        const entry = { source: 'reading', sourceId: 'sample', title: 'Sample', question: '',
          term: from, alternative: '', gloss, core: true, category: 'P1', frequency: 'high',
          difficulty: '', detail: { passage: 'We can ' + alternative + ' it.', meaning: gloss } }
        rows.push({ ...entry, alternative }, entry)
      }
      if (term) return rows.filter(item => [item.term, item.alternative]
        .some(value => value.toLowerCase() === term.trim().toLowerCase()))
      return rows.filter(item => !item.alternative === words)
    },
    vocab_expression_progress: () => clone(Object.fromEntries(state.settings
      .filter(row => row.namespace === 'expression-study' && row.key.startsWith('item:')
        && typeof row.value?.identity === 'string')
      .map(({ value }) => [value.identity, value.state]))),
    vocab_expression_history: ({ limit, offset }) => {
      const rows = state.settings.filter(row => row.namespace === 'expression-study'
        && row.key.startsWith('round:') && Array.isArray(row.value?.results))
        .sort((a, b) => b.value.time - a.value.time || a.key.localeCompare(b.key))
      const items = rows.slice(offset, offset + Math.min(50, Math.max(1, limit)))
        .map(({ key, value: { mode, time, total, hits, elapsed, results } }) =>
          ({ key, mode, time, total, hits, elapsed, answered: results.length }))
      return { items, total: rows.length }
    },
    vocab_expression_results: ({ roundKey }) => {
      const entry = state.settings.find(row => row.namespace === 'expression-study'
        && row.key.startsWith('round:') && row.key === roundKey)
      if (!Array.isArray(entry?.value?.results)) throw fail('enrichment.error', 'Missing expression round', 'invalid_input')
      return clone(entry.value.results)
    },
    vocab_merge_wordlist: ({ listId, entries }) => {
      const tags = { default: 'ielts-core', custom: 'custom', listening: 'listening',
        'spelling-errors-p1': 'listening-spelling-p1', 'spelling-errors-p4': 'listening-spelling-p4',
        'spelling-errors-master': 'listening-spelling', 'reading-highlights': 'reading' }
      const tag = Object.hasOwn(tags, listId) ? tags[listId] : null
      const setting = (namespace, key) => state.settings.find(row => row.namespace === namespace && row.key === key)
      const collections = clone(setting('frontend-preferences', 'vocabulary-custom-lists')?.value || [])
      const named = collections.find(list => list.id === listId)
      if (!tag && !named) throw fail('vocab.wordlist', '目标词表已不可用', 'invalid_input')
      const normalized = entries.map(entry => entry.term.trim().toLowerCase().replace(/^[\s.,;:!?"'()[\]“”‘’]+|[\s.,;:!?"'()[\]“”‘’]+$/gu, ''))
      if (!entries.length || entries.length > 5000 || normalized.some(term => !term || term.length > 200)
          || new Set(normalized).size !== entries.length
          || entries.some(entry => entry.freq != null && (!Number.isFinite(entry.freq) || entry.freq < 0 || entry.freq > 1))) {
        throw fail('vocab.wordlist', '词表包含无效或重复词条', 'invalid_input')
      }
      const now = new Date().toISOString()
      const content = clone(setting('vocabulary-list-content', listId)?.value || {})
      const order = tag ? (setting('vocabulary-list-order', listId)?.value || []).slice() : named.members.slice()
      const itemsByTerm = new Map([...vocabulary.values()].map(item => [item.normalizedTerm, item]))
      const counts = { added: 0, updated: 0, unchanged: 0 }
      entries.forEach((entry, index) => {
        const term = normalized[index]
        const old = itemsByTerm.get(term)
        const item = old || { id: idFrom('vocab'), term: entry.term.trim(), normalizedTerm: term,
          definition: entry.definition, phonetic: entry.phonetic, example: entry.example, tags: [], createdAt: now, updatedAt: now }
        const member = tag ? item.tags.includes(tag) : order.includes(item.id)
        const patch = Object.fromEntries(['definition', 'phonetic', 'example', 'freq'].flatMap(key => {
          const incoming = typeof entry[key] === 'string' ? entry[key].trim() : entry[key]
          const original = content[item.id] || {}
          const existing = Object.hasOwn(original, key) ? original[key] : item[key]
          return incoming != null && incoming !== '' && incoming !== existing ? [[key, incoming]] : []
        }))
        if (!member) order.push(item.id)
        if (!member && tag) item.tags = [...item.tags, tag]
        if (Object.keys(patch).length) content[item.id] = { ...content[item.id], ...patch }
        vocabulary.set(item.id, item)
        counts[!member ? 'added' : Object.keys(patch).length ? 'updated' : 'unchanged']++
      })
      const put = (namespace, key, value) => {
        const current = setting(namespace, key)
        if (current) Object.assign(current, { value, updatedAt: now })
        else state.settings.push({ namespace, key, value, updatedAt: now })
      }
      put('vocabulary-list-content', listId, content)
      if (tag) put('vocabulary-list-order', listId, order)
      else {
        named.members = order
        put('frontend-preferences', 'vocabulary-custom-lists', collections)
      }
      return bare(counts)
    },
    vocab_upsert: ({ cmd }) => {
      const normalizedTerm = String(cmd.term).trim().toLowerCase()
      const existing = [...vocabulary.values()].find(item => item.normalizedTerm === normalizedTerm)
      const updatedAt = new Date().toISOString()
      const item = { ...existing, ...cmd, id: existing?.id || cmd.id || idFrom('vocab'),
        tags: [...new Set([...(existing?.tags || []), ...(cmd.tags || [])])],
        normalizedTerm, createdAt: existing?.createdAt || updatedAt, updatedAt }
      vocabulary.set(item.id, item)
      return item
    },
    vocab_list: ({ limit = 100, offset = 0 }) => [...vocabulary.values()]
      .sort((a, b) => String(b.updatedAt || '').localeCompare(String(a.updatedAt || '')) || a.id.localeCompare(b.id))
      .slice(offset, offset + limit).map(shown),
    vocab_list_metadata: () => bare(clone(Object.values(state.vocabLists.metadata))),
    vocab_wordbook_answer_summary: ({ listId }) => {
      const rows = new Map()
      const recognition = new Set(state.settings.filter(row =>
        row.namespace === 'vocabulary-recognition-sessions').map(row => row.key))
      const add = (answer, mode, correct) => {
        if ((answer.listId ?? '') !== (listId ?? '')) return
        const key = JSON.stringify([answer.itemId, mode])
        const row = rows.get(key) ?? { itemId: answer.itemId, mode, attempts: 0, correct: 0 }
        row.attempts++
        if (correct) row.correct++
        rows.set(key, row)
      }
      for (const answer of state.vocabAnswers ?? []) {
        if (answer.cycleType != null) continue
        add(answer, recognition.has(answer.sessionId) ? 'recognition' : 'review', answer.grade >= 2)
      }
      for (const answer of state.dictationAnswers ?? []) {
        if (answer.correct != null || answer.skipped) add(answer, 'dictation', answer.correct)
      }
      return bare([...rows.values()])
    },
    vocab_record_answer: ({ cmd }) => {
      const answers = (state.vocabAnswers ||= [])
      const { requestId, intraGrades = null, ...rest } = cmd
      const stored = answers.find(answer => answer.id === requestId)
      if (stored && JSON.stringify({ ...stored, answeredAt: null }) !== JSON.stringify({ id: requestId, ...rest, intraGrades: undefined, answeredAt: null })) {
        throw fail('vocab.answer_conflict', '此作答请求已使用', 'conflict')
      }
      if (!stored) {
        const { intraGrades: _omit, ...record } = { id: requestId, ...rest, answeredAt: cmd.answeredAt || new Date().toISOString() }
        answers.push(record)
      }
      const first = answers.find(answer => answer.itemId === cmd.itemId && answer.sessionId === cmd.sessionId)
      const scheduled = !stored && (cmd.cycleType == null || cmd.final)
        && reviewWord(vocabulary.get(cmd.itemId), intraGrades?.[0] ?? cmd.grade, first.answeredAt)
      return { answerId: requestId, item: shown(vocabulary.get(cmd.itemId)), scheduled }
    },
    // Dictation: a deliberately small in-memory model. The Rust rule
    // (spelling_match.rs) is authoritative; this only folds case and spaces.
    vocab_record_dictation_answer: ({ cmd }) => {
      const log = (state.dictationAnswers ||= [])
      const fold = text => String(text || '').toLowerCase().replace(/[^a-z0-9']+/g, '')
      const item = vocabulary.get(cmd.itemId)
      if (!item) throw fail('vocab.dictation_item_missing', '单词不存在', 'invalid_input')
      const typed = cmd.skipped ? '' : fold(cmd.spellingAnswer)
      const correct = typed ? item.term.split('/').some(part => fold(part) === typed) : null
      if (!log.some(row => row.requestId === cmd.requestId)) {
        const answeredAt = cmd.answeredAt || new Date().toISOString()
        log.push({ ...cmd, correct, answeredAt })
        if (cmd.skipped || correct === false) reviewWord(item, 0, answeredAt)
      }
      return { answerId: cmd.requestId, correct }
    },
    vocab_dictation_mistakes: () => {
      const known = new Set(state.dictationKnown || [])
      const byItem = new Map()
      for (const row of state.dictationAnswers || []) {
        if (known.has(row.itemId)) continue
        const entry = byItem.get(row.itemId) || { wrong: 0, streak: 0, last: null }
        const missed = row.skipped || row.correct === false
        if (missed) Object.assign(entry, { wrong: entry.wrong + 1, streak: 0, last: row })
        else if (row.correct) entry.streak += 1
        byItem.set(row.itemId, entry)
      }
      return bare([...byItem.entries()]
        .filter(([, entry]) => entry.wrong && entry.streak < 2)
        .map(([itemId, { wrong, last }]) => ({
          itemId, wrongCount: wrong, lastWrongAnswer: last.skipped ? null : last.spellingAnswer ?? null,
          lastWrongAt: last.answeredAt, listId: last.listId ?? null, practiceMode: last.practiceMode ?? null
        }))
        .sort((a, b) => b.lastWrongAt.localeCompare(a.lastWrongAt)))
    },
    vocab_dictation_known_ids: () => bare([...(state.dictationKnown || [])]),
    vocab_dictation_set_known: ({ itemIds = [], known }) => {
      const set = new Set(state.dictationKnown || [])
      for (const id of itemIds) known ? set.add(id) : set.delete(id)
      state.dictationKnown = [...set]
      return null
    },
    vocab_dictation_dismiss_mistakes: ({ itemIds = [] }) => {
      const drop = new Set(itemIds)
      state.dictationAnswers = (state.dictationAnswers || []).filter(row => !drop.has(row.itemId))
      return null
    },
    vocab_dictation_stats: ({ days = 7 }) => {
      const today = new Date().toISOString().slice(0, 10)
      const daily = Array.from({ length: days }, (_, back) => {
        const date = new Date(Date.now() - (days - 1 - back) * 86400000).toISOString().slice(0, 10)
        const rows = (state.dictationAnswers || []).filter(row => row.answeredAt.slice(0, 10) === date)
        return { date, learned: new Set(rows.map(row => row.itemId)).size, reviewed: 0,
          answers: rows.length, correct: rows.filter(row => row.correct).length, minutes: Math.ceil(rows.length / 4) }
      })
      const todayRow = daily[daily.length - 1]
      return { today: { ...todayRow }, daily,
        totals: { learned: new Set((state.dictationAnswers || []).map(row => row.itemId)).size,
          minutes: daily.reduce((sum, row) => sum + row.minutes, 0), openMistakes: 0, known: (state.dictationKnown || []).length },
        due: [0, 1, 2, 3].map(ahead => ({ date: new Date(Date.parse(today) + ahead * 86400000).toISOString().slice(0, 10), count: 0 })),
        byMode: [] }
    },
    vocab_dictation_word_audio: () => null,
    vocab_answer_history: ({ itemId, limit = 20 }) => (state.vocabAnswers || [])
      .filter(answer => answer.itemId === itemId)
      .reverse()
      .slice(0, Math.min(50, Math.max(1, limit))),
    vocab_delete: ({ id }) => {
      if (!vocabulary.delete(id)) return false
      for (const [key, row] of Object.entries(state.vocabLists.metadata)) {
        if (row.itemId === id) delete state.vocabLists.metadata[key]
      }
      return true
    }
  }
  Object.assign(handlers, createCompanionHandlers(host, {
    planEdits: checklist.planForNina,
    undoEdits: checklist.undoForNina,
    feedbackFor: (id) => coachFeedback.find(({ record }) => record.coachMessageId === id
      && ['thumbs_up', 'thumbs_down'].includes(record.feedbackKind))?.record.feedbackKind,
    cardStateFor: (id) => ownOf(memoryCards, `${id}:0`)?.state
  }))
  return handlers
}

const listKey = (listId, itemId) => `${listId}\u0000${itemId}`

// Drop a list's per-word rows (all of them, or only the given word ids).
function dropListEntries(store, listId, itemIds = null) {
  for (const [key, entry] of Object.entries(store)) {
    if (entry.listId === listId && (!itemIds || itemIds.has(entry.itemId))) delete store[key]
  }
}

const PROMPT_POINTS = [
  ['writing', 'task1_scoring'],
  ['writing', 'task2_scoring'],
  ['writing', 'review'],
  ['writing', 'lexical'],
  ['coach', 'reading'],
  ['coach', 'listening'],
  ['coach', 'writing'],
  ['coach', 'companion'],
  ['agent', 'reading_review'],
  ['agent', 'workspace'],
].map(([group, key]) => ({ pointId: `${group}.${key}`, group, maxChars: group === 'writing' ? 8000 : 2000 }))

function activePromptProfile(state) {
  const store = state.promptProfiles
  return store.profiles.find((profile) => profile.id === store.activeId) || null
}

function requirePromptProfile(state, id) {
  const profile = state.promptProfiles.profiles.find((item) => item.id === id)
  if (!profile) throw fail('prompt.profile_not_found', '快照不存在')
  return profile
}

function createPromptProfile(state, name, source = null) {
  const profile = { id: idFrom('profile'), name, items: { ...(source?.items || {}) }, updatedAt: new Date().toISOString() }
  state.promptProfiles.profiles.push(profile)
  state.promptProfiles.activeId = profile.id
  return profile
}

function promptProfilesState(state) {
  const { activeId, profiles } = state.promptProfiles
  return {
    activeId,
    profiles: profiles.map((profile) => ({
      id: profile.id,
      name: profile.name,
      isActive: profile.id === activeId,
      updatedAt: profile.updatedAt,
      customizedPoints: Object.keys(profile.items),
    })),
  }
}
