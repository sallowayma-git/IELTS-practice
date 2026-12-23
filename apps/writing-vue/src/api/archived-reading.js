import { invokeData } from './tauri-bridge.js'
import { suiteDisplayQuestionCount } from '../modules/practice-reading/suiteNumbering.js'

// Only the storage boundary knows the old UUID and P1/P2/P3 addressing.
// View IDs are local to this suite. Provider submission IDs stay on the host.
const prefix = 'archive-'
export const isArchivedReading = id => String(id).startsWith(prefix)
const originalId = id => id.slice(prefix.length)

export function archivedLocation(id, query = {}, completed = false) {
  const sessionId = prefix + id
  const part = /^P[123]$/.test(query.part) ? String(Number(query.part[1]) - 1) : query.part
  return {
    name: completed ? 'PracticeReadingSuiteReview' : 'PracticeReadingSuite',
    params: { sessionId }, query: { ...query, part, suiteSessionId: sessionId }
  }
}

export async function listArchivedReading() {
  const rows = await invokeData('online_suite_list')
  return rows.map(row => ({ ...row, location: archivedLocation(row.id, {}, row.status === 'completed') }))
}

function score(correct, totalQuestions, durationMs) {
  return { correct, totalQuestions, duration: Math.round(durationMs / 1000),
    percentage: totalQuestions ? Math.round(correct / totalQuestions * 1000) / 10 : 0 }
}

// Old local keys may use Q1, 1 or q1. Keep the paper's original spelling for controls.
const normalized = id => String(id).trim().toLowerCase().replace(/^q?0*(\d+)$/, 'q$1')

function answerRows(order, answers, rows = []) {
  const comparisons = new Map(rows.map(row => [normalized(row.questionId), row]))
  const values = new Map(Object.entries(answers).map(([id, value]) => [normalized(id), value]))
  return order.map(questionId => {
    const key = normalized(questionId)
    const row = comparisons.get(key)
    return { questionId, answer: values.get(key) ?? row?.userAnswer ?? null,
      isCorrect: row?.isCorrect ?? null, weight: row?.weight ?? 1, questionKind: row?.questionKind }
  })
}

function answeredCount(answers, displayMap) {
  return answers.reduce((count, { questionId, answer }) => {
    const filled = [answer].flat().filter(value => String(value ?? '').trim()).length
    return count + Math.min(filled, suiteDisplayQuestionCount(displayMap[questionId]))
  }, 0)
}

function savedPaper(slot) {
  const { payload, review } = slot
  if (!review || !payload) return payload
  const answerKey = { ...review.answerKey }
  const correct = new Map((review.rows || []).map(row => [normalized(row.questionId), row.correctAnswer]))
  for (const id of payload.questionOrder || []) {
    if (answerKey[id] == null) answerKey[id] = correct.get(normalized(id))
  }
  return { ...payload, answerKey, reviewExplanations: review.reviewExplanations,
    studyMaterial: review.studyMaterial ?? payload.studyMaterial }
}

function savedEntry(slot, index, suiteId, completedAt) {
  const { part: category, title, durationMs, fingerprint, review, payload } = slot
  const assetId = suiteId + '-' + category
  const done = slot.status === 'completed'
  const attempt = {
    id: 'reading-' + assetId, assetId, suiteId, activity: 'reading', mode: 'suite', titleSnapshot: title,
    answers: answerRows(payload?.questionOrder || [], slot.answers, review?.rows || []),
    durationMs, status: done ? 'completed' : 'draft', correctCount: slot.correct, questionCount: slot.total,
    scoreValue: slot.total ? slot.correct / slot.total : null, completedAt: done ? completedAt : null
  }
  const asset = { id: assetId, title, category, fingerprint, activity: 'reading', payload: savedPaper(slot) }
  return { assetId, title, category, index, attemptId: done ? attempt.id : null, status: done ? 'submitted' : 'pending',
    scoreInfo: done ? score(slot.correct, slot.total, durationMs) : null,
    missingSnapshot: !payload, loadError: slot.error,
    snapshot: { asset, detail: { attempt, submittedAssetFingerprint: fingerprint } } }
}

export function archivedSession(record, currentAssetId) {
  const sessionId = prefix + record.id
  const sequence = record.slots.map((slot, i) => savedEntry(slot, i, sessionId, record.completedAt))
  const passages = sequence.map(({ assetId, category, snapshot }, index) => {
    const { displayMap = {} } = record.slots[index]
    const { answers, durationMs } = snapshot.detail.attempt
    const questionCount = Object.values(displayMap).reduce((sum, label) => sum + suiteDisplayQuestionCount(label), 0)
    return { assetId, category, fingerprint: snapshot.asset.fingerprint, displayMap, durationMs,
      questionCount, answeredCount: answeredCount(answers, displayMap) }
  })
  const elapsedMs = passages.reduce((sum, item) => sum + item.durationMs, 0)
  const selections = record.slots.map(({ provider, part, title, assetId }) => ({ provider, part, title, assetId }))
  const sentAssetIds = sequence.filter(item => record.slots[item.index].status === 'submitting').map(item => item.assetId)
  const open = sequence.filter(item => !item.missingSnapshot && item.status !== 'submitted')
  const current = open.find(item => item.assetId === currentAssetId) || open[0]
  if (current) current.status = 'active'
  const now = Date.now()
  return {
    sessionId, activity: 'reading', flowMode: 'classic', status: record.status, updatedAt: record.updatedAt,
    sequence, sentAssetIds, currentIndex: current?.index ?? -1,
    workflow: { selectionMode: 'custom', elapsedMs, passages },
    timer: { source: 'suite', anchorMs: now - elapsedMs, pausedAtMs: now, pausedOffsetMs: 0, running: false, mode: 'elapsed' },
    aggregate: { ...score(record.correct, record.total, elapsedMs), totalPassages: sequence.length,
      submittedPassages: sequence.filter(item => item.status === 'submitted').length },
    canCancel: false, canCompare: false, canAnnotate: false,
    allowSubmitAll: sequence.every(item => !item.missingSnapshot),
    restartSource: { legacySuiteId: record.id, selections }
  }
}

async function get(id, { assetId, fillMissing = false } = {}) {
  const record = await invokeData('online_suite_get', { suiteId: originalId(id), fillMissing })
  return archivedSession(record, assetId)
}

async function review(id) {
  const suite = await get(id)
  const passages = suite.sequence.map(entry => ({
    entry, displayMap: suite.workflow.passages[entry.index].displayMap,
    resourceAvailable: !entry.missingSnapshot, detail: entry.status === 'submitted' ? entry.snapshot.detail : null
  }))
  return { suite, passages, canAiReview: false }
}

async function save(draft, suite) {
  const entry = suite.sequence.find(item => item.assetId === draft.assetId)
  const previous = entry.snapshot.detail.attempt
  const clock = draft.timerSnapshot
  const elapsedMs = Math.max(suite.workflow.elapsedMs,
    (clock.pausedAtMs ?? clock.actualEndTimeMs ?? Date.now()) - clock.anchorMs - clock.pausedOffsetMs)
  const durationMs = previous.durationMs + (elapsedMs - suite.workflow.elapsedMs)
  const updatedAt = await invokeData('online_suite_save', {
    suiteId: originalId(suite.sessionId), part: entry.category, answers: draft.answers,
    durationMs, expectedUpdatedAt: draft.expectedUpdatedAt
  })
  const answers = answerRows(entry.snapshot.asset.payload.questionOrder || [], draft.answers)
  const attempt = { ...previous, answers, durationMs }
  const sequence = suite.sequence.slice()
  sequence[entry.index] = { ...entry, snapshot: { ...entry.snapshot, detail: { ...entry.snapshot.detail, attempt } } }
  const passages = suite.workflow.passages.slice()
  const passage = passages[entry.index]
  passages[entry.index] = { ...passage, durationMs, answeredCount: answeredCount(answers, passage.displayMap) }
  return { attempt, suiteSession: { ...suite, sequence, updatedAt, timer: clock,
    workflow: { ...suite.workflow, passages, elapsedMs } } }
}

async function submit({ suiteId, assetId, expectedUpdatedAt }, suite) {
  const part = assetId == null ? null : suite.sequence.find(item => item.assetId === assetId).category
  const result = await invokeData('online_suite_submit', { suiteId: originalId(suiteId), part, expectedUpdatedAt })
  const next = archivedSession(result.suite, result.failed ? assetId : null)
  const submitted = next.sequence
    .filter(entry => entry.status === 'submitted' && suite.sequence[entry.index].status !== 'submitted')
    .map(({ assetId, attemptId }) => ({ assetId, attemptId }))
  return { suite: next, submitted, failed: result.failed }
}

// The old schema has no cursor. Its route selects the current passage on reopen.
function progress({ nextIndex }, _version, suite) {
  return { ...suite, currentIndex: nextIndex }
}

export const archivedReading = { get, review, save, submit, progress }
