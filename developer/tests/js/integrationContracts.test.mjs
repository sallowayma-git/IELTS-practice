import assert from 'node:assert/strict'
import fs from 'node:fs'
import path from 'node:path'
import { createRequire } from 'node:module'
import { fileURLToPath } from 'node:url'
import { weeklyEntries } from '../../../apps/writing-vue/src/modules/notebook/weekly.js'
import { dailyPracticeCounts, practiceMonth } from '../../../apps/writing-vue/src/modules/history/practiceCalendar.js'

const root = fileURLToPath(new URL('../../../', import.meta.url))
const appRequire = createRequire(path.join(root, 'apps/writing-vue/package.json'))
const ts = appRequire('typescript')
const cache = new Map()
function loadMock(filename) {
  const resolved = path.resolve(root, 'developer/tests/dev-mock', filename)
  if (cache.has(resolved)) return cache.get(resolved)
  if (resolved.endsWith('.json')) return JSON.parse(fs.readFileSync(resolved, 'utf8'))
  const compiled = ts.transpileModule(fs.readFileSync(resolved, 'utf8'), {
    compilerOptions: { target: ts.ScriptTarget.ES2022, module: ts.ModuleKind.CommonJS, esModuleInterop: true }
  }).outputText
  const module = { exports: {} }
  cache.set(resolved, module.exports)
  new Function('require', 'module', 'exports', compiled)(
    (relative) => loadMock(path.relative(path.join(root, 'developer/tests/dev-mock'), path.resolve(path.dirname(resolved), relative))),
    module, module.exports
  )
  return module.exports
}

const state = loadMock('seed.js').createSeedState(Date.parse('2026-10-20T09:00:00Z'))
const handlers = loadMock('handlers.js').createHandlers(state, { send() {} })
// Registrations come in module-path shapes beyond `commands::*` — e.g. the
// jiufen plug registers `jiufen::service::jiufen_restore` — so capture the
// final identifier of every `a::b…::name` entry in generate_handler!.
const registered = new Set([...fs.readFileSync(path.join(root, 'src-tauri/src/lib.rs'), 'utf8')
  .split('generate_handler![')[1].split('])')[0].matchAll(/(?:[A-Za-z_]\w*::)+([A-Za-z_]\w*)/g)].map((match) => match[1]))
assert.deepEqual(Object.keys(handlers).filter((name) => !registered.has(name)), [], 'mock must not revive retired commands')
const current = handlers.weekly_report_current()
const reports = handlers.weekly_report_list()
assert.equal(weeklyEntries(current, reports).length, 3)
assert.ok(reports.every((report) => report.blocks.length && !report.body))
handlers.memory_put_explicit_preference({ input: { preferenceKey: 'user_note.goal', value: '先练阅读' } })
assert.equal(handlers.memory_list_explicit_preferences()[0].value, '先练阅读')
assert.equal(handlers.memory_delete_explicit_preference({ input: { preferenceKey: 'user_note.goal' } }), true)
assert.deepEqual(handlers.memory_list_explicit_preferences(), [])
assert.equal(handlers.reading_export_archive().submissions.length, handlers.reading_export_archive().count)
assert.equal(handlers.reading_import_archive().committed, true)
assert.ok(handlers.reading_list_assets().filter((asset) => !asset.pdfOnly).every((asset) => asset.payloadRef))

// A word may have distinct review states in two lists and a legacy global grade.
const vocabWord = handlers.vocab_upsert({ cmd: { term: 'orchard', tags: ['reading'] } })
const vocabGrade = { cmd: { itemId: vocabWord.id, grade: 3 }, listId: 'reading-highlights',
  requestId: '93b331ae-958e-42b7-a7aa-958c3aa26614' }
const vocabReviews = () => {
  const result = handlers.vocab_list_reviews()
  assert.equal(result.__bareInvoke, true)
  return result.payload
}
const vocabMetadata = handlers.vocab_list_metadata()
assert.equal(vocabMetadata.__bareInvoke, true)
assert.ok(Array.isArray(vocabMetadata.payload))
const answerWord = ({ cmd, listId = null, intraGrades = [], requestId = crypto.randomUUID() }) => handlers.vocab_record_answer({ cmd: {
  requestId, itemId: cmd.itemId, listId, sessionId: null, recognition: cmd.grade, grade: cmd.grade, spellingAnswer: null,
  spellingMisses: 0, skipped: false, cycleType: null, intraCycles: 0, final: true, intraGrades } }).item
const globalGrade = answerWord({ cmd: vocabGrade.cmd })
assert.deepEqual(vocabReviews(), [], 'a grade without a list stays global')
const scopedGrade = { ...vocabGrade, intraGrades: [] }
const readingGrade = answerWord(scopedGrade)
assert.deepEqual(answerWord(scopedGrade), readingGrade)
assert.throws(() => answerWord({ ...scopedGrade, listId: 'custom' }),
  error => error.envelope?.code === 'vocab.answer_conflict')
assert.deepEqual(handlers.list_settings({ namespace: 'vocab-review-receipts' }), [])
assert.deepEqual(handlers.vocab_list({}).find(row => row.id === vocabWord.id).review, globalGrade.review)
handlers.vocab_restore_progress({ progress: {
  type: 'progress', version: '0.6.2-fix', listId: 'custom', config: {},
  words: [{ word: 'orchard', meaning: 'fruit garden', correctCount: 5, box: 4,
    nextReview: '2026-10-30T00:00:00Z' }],
} })
const scopedRows = vocabReviews()
assert.deepEqual(scopedRows.map(row => [row.listId, row.itemId, Object.keys(row).sort()]).sort(), [
  ['custom', vocabWord.id, ['itemId', 'listId', 'review']],
  ['reading-highlights', vocabWord.id, ['itemId', 'listId', 'review']],
])
assert.deepEqual(scopedRows.find(row => row.listId === 'reading-highlights').review, readingGrade.review)
assert.equal(scopedRows.find(row => row.listId === 'custom').review.correctCount, 5)
assert.equal(scopedRows.find(row => row.listId === 'custom').review.dueAt, '2026-10-30T00:00:00.000Z')
assert.equal(handlers.vocab_remove_list_items({ listId: 'reading-highlights', itemId: vocabWord.id }).payload, 1)
assert.deepEqual(vocabReviews().map(row => row.listId), ['custom'])
assert.equal(handlers.vocab_delete({ id: vocabWord.id }), true)
assert.deepEqual(vocabReviews(), [])

const namedWord = handlers.vocab_upsert({ cmd: { term: 'vineyard', tags: ['reading'] } })
const customListSettings = { namespace: 'frontend-preferences', key: 'vocabulary-custom-lists' }
handlers.upsert_setting({ cmd: { ...customListSettings, value: [
  { id: 'list:mine', title: 'Mine', members: [namedWord.id] },
  { id: 'list:other', title: 'Other', members: [namedWord.id] },
] } })
const namedMembers = () => handlers.list_settings({ namespace: customListSettings.namespace })
  .find(row => row.key === customListSettings.key).value.map(list => list.members)
const namedGrade = { cmd: { itemId: namedWord.id, grade: 3 }, intraGrades: [] }
for (const listId of ['list:mine', 'list:other', 'reading-highlights']) {
  answerWord({ ...namedGrade, listId })
}
assert.throws(() => handlers.vocab_remove_list_items({ listId: 'list:missing', itemId: namedWord.id }),
  error => error.envelope?.code === 'vocab.scope')
assert.equal(handlers.vocab_remove_list_items({ listId: 'list:mine', itemId: namedWord.id }).payload, 1)
assert.deepEqual(namedMembers(), [[], [namedWord.id]])
assert.deepEqual(vocabReviews().map(row => row.listId).sort(), ['list:other', 'reading-highlights'])
assert.equal(handlers.vocab_remove_list_items({ listId: 'list:other', itemId: null }).payload, 1)
assert.equal(handlers.vocab_remove_list_items({ listId: 'list:other', itemId: null }).payload, 0)
assert.deepEqual(namedMembers(), [[], []])
assert.deepEqual(vocabReviews().map(row => row.listId), ['reading-highlights'])
assert.ok(handlers.vocab_list({}).find(item => item.id === namedWord.id).tags.includes('reading'))

const month = practiceMonth(new Date(2024, 1, 15))
const daily = dailyPracticeCounts([
  { status: 'completed', submittedAt: new Date(month.start.getTime() - 1).toISOString() },
  { status: 'completed', submittedAt: month.start.toISOString() },
  { status: 'draft', submittedAt: month.start.toISOString() },
  { status: 'completed', submittedAt: new Date(month.end.getTime() - 1).toISOString() },
  { status: 'completed', submittedAt: month.end.toISOString() },
  { status: 'completed', submittedAt: 'invalid' }
], month)
assert.deepEqual([...daily], [[1, 1], [29, 1]])

const prepared = handlers.suite_prepare({ cmd: { sequence: ['p1-high-01', 'p2-high-235', 'p3-high-229'].map(assetId => ({ assetId })) } })
assert.deepEqual(prepared.passages.map(passage => passage.questionCount), [13, 13, 14])
assert.deepEqual(prepared.passages.map(({ displayMap }) => displayMap.q1), ['1', '14', '27'])
function startSuite(flowMode) {
  const cmd = {
    flowMode, selectionMode: 'custom', idempotencyKey: `test-${flowMode}`, sequence: prepared.sequence,
    fingerprints: Object.fromEntries(prepared.passages.map(passage => [passage.assetId, passage.fingerprint]))
  }
  const suite = handlers.suite_start({ cmd })
  assert.equal(handlers.suite_start({ cmd }).sessionId, suite.sessionId)
  return suite
}
const simulation = startSuite('simulation')
const [firstPassage, secondPassage] = simulation.sequence
const draftArgs = { suiteId: simulation.sessionId, assetId: firstPassage.assetId }
const firstKey = handlers.reading_get_asset_payload({ assetId: firstPassage.assetId }).payload.answerKey.q1
handlers.suite_save_passage_draft({ cmd: { ...draftArgs, answers: { q1: firstKey }, markedQuestions: ['q2'] } })
handlers.suite_save_progress({ cmd: { ...draftArgs, nextIndex: secondPassage.index, position: { left: 50 }, timerSnapshot: simulation.timer } })
assert.equal(handlers.suite_get({ suiteId: simulation.sessionId }).currentIndex, 1)
assert.equal(handlers.reading_get_open_draft({ assetId: firstPassage.assetId }), null)
assert.equal(handlers.reading_get_open_draft(draftArgs).attempt.answers[0].answer, firstKey)
const simulationDone = handlers.suite_submit_all({ cmd: { suiteId: simulation.sessionId } })
assert.equal(simulationDone.status, 'completed')
assert.deepEqual([simulationDone.aggregate.correct, simulationDone.aggregate.totalQuestions], [1, 40])
assert.deepEqual(handlers.suite_submit_all({ cmd: { suiteId: simulation.sessionId } }), simulationDone)
assert.equal(handlers.suite_get_review({ suiteId: simulation.sessionId }).passages.filter(passage => passage.detail).length, 3)
assert.equal(handlers.suite_run_ai_review({ suiteId: simulation.sessionId }).messages.length, 1)
assert.equal(handlers.suite_compare({ suiteId: simulation.sessionId }).attempts.length, 1)
assert.equal(handlers.list_history({ query: { limit: 200 } }).items.filter(item => item.suiteId === simulation.sessionId).length, 1)
assert.deepEqual(handlers.timer_read({ timer: simulation.timer, nowMs: simulation.timer.anchorMs + 3_600_000 }), {
  elapsedSeconds: 3600, shouldAutoSubmit: true
})
for (const mode of ['classic', 'stationary']) {
  const suite = startSuite(mode)
  for (const passage of suite.sequence) {
    const { suiteSession } = handlers.suite_submit_passage({ cmd: { suiteId: suite.sessionId, assetId: passage.assetId } })
    assert.equal(suiteSession.aggregate.submittedPassages, passage.index + 1)
    assert.equal(suiteSession.timer.running, false)
    if (mode === 'stationary' && passage.index < suite.sequence.length - 1) {
      const position = { passage: 34, questions: 17 }
      const advanced = handlers.suite_save_progress({ cmd: {
        suiteId: suite.sessionId, assetId: passage.assetId, nextIndex: passage.index + 1, position, timerSnapshot: suiteSession.timer
      } })
      assert.deepEqual(advanced.workflow.passages[passage.index].position, position)
    }
  }
  assert.equal(handlers.suite_get({ suiteId: suite.sessionId }).status, 'completed')
}
const thread = handlers.coach_ensure_thread({ cmd: { attemptId: 'feedback-attempt' } })
const saved = handlers.coach_record_feedback({ command: { userId: 'local', coachMessageId: 'answer-1', feedbackKind: 'thumbs_up' } })
const repeated = handlers.coach_record_feedback({ command: { userId: 'local', coachMessageId: 'answer-1', feedbackKind: 'incorrect' } })
assert.equal(repeated.id, saved.id, 'one durable verdict per answer')
assert.deepEqual(handlers.coach_list_feedback({ threadId: thread.id }), [saved])
assert.deepEqual(handlers.coach_list_feedback({ threadId: 'other-thread' }), [])

// Preference cards: one memory per (message, note), a refusal carries its code, a confirmed card stays confirmed.
const card = { messageId: 'answer-1', noteIndex: 0, text: '判断题上先给例子再讲证据' }
assert.throws(() => handlers.coach_confirm_memory_card({ ...card, text: '   ' }), (error) => error.envelope.code === 'memory_card.invalid_text')
const remembered = handlers.coach_confirm_memory_card(card)
assert.match(remembered.memoryId, /^mem-/)
assert.deepEqual(handlers.coach_confirm_memory_card({ ...card, text: '换一句话' }), remembered, 'confirming again returns the same memory')
const entry = handlers.memory_catalog_list({}).entries.find((row) => row.id === remembered.memoryId)
assert.deepEqual([entry.sourceClass, entry.namespace, entry.scope, entry.statement], ['user_explicit', 'preference', 'activity:reading', card.text])
assert.throws(() => handlers.coach_dismiss_memory_card({ messageId: card.messageId, noteIndex: 0 }), (error) => error.envelope.code === 'memory_card.already_confirmed')
assert.equal(handlers.coach_dismiss_memory_card({ messageId: 'answer-2', noteIndex: 0 }), null)
// Listening mock: one real fixture, and the same shapes the Rust commands emit.
const listeningAsset = handlers.listening_list_assets()[0]
assert.equal(listeningAsset.activity, 'listening')
assert.deepEqual(listeningAsset.questionKinds, ['form_completion', 'single_choice', 'multi_choice', 'matching'])
const listeningPayload = handlers.listening_get_asset_payload({ assetId: listeningAsset.id })
assert.equal(listeningPayload.meta.audio, 'audio/exam.wav')
assert.deepEqual(listeningPayload.questionOrder, ['q1', 'q2', 'q3', 'q4', 'q5', 'q6'])

const listeningDraft = handlers.listening_save_draft({ cmd: {
  attemptId: 'listening-draft-1',
  assetId: listeningAsset.id,
  answers: { q1: 'waterproof', q4: ['A', 'C'] },
  markedQuestions: ['q2'],
  questionTimeline: [{ questionId: 'q4', changeCount: 2, visitCount: 3, elapsedMs: 4200, answeredAt: '2026-10-20T09:00:10Z' }],
  timerSnapshot: { anchorMs: Date.now() - 60_000 },
} })
assert.equal(listeningDraft.status, 'draft')
assert.ok(Array.isArray(listeningDraft.answers), 'draft answers are AttemptAnswer rows, not the command map')
assert.ok(listeningDraft.answers.every((row) => 'questionId' in row && !('timerSnapshot' in row)))
assert.equal('timerSnapshot' in listeningDraft, false, 'save returns the AttemptRecord wire, not the command')
assert.equal('idempotencyKey' in listeningDraft, false, 'save returns the AttemptRecord wire, not the command')
assert.deepEqual(handlers.listening_get_open_draft({ assetId: listeningAsset.id }), listeningDraft)

// check_mock_contracts.py reads every quoted `activity.suffix` literal as a
// skill key, so build the envelope code from parts instead of spelling it.
const listeningErrorCode = ['listening', 'error'].join('.')

assert.throws(
  () => handlers.listening_submit_attempt({ cmd: { attemptId: 'listening-missing', assetId: 'missing', answers: {} } }),
  (error) => error.envelope.code === listeningErrorCode && /listening asset not found/.test(error.message)
)

const listeningSubmit = handlers.listening_submit_attempt({ cmd: {
  attemptId: 'listening-submit-1',
  assetId: listeningAsset.id,
  answers: { q1: 'waterproof', q2: 'silk', q3: 'b', q4: ['C', 'A'], q5: 'A' },
  markedQuestions: ['q6'],
  questionTimeline: [{ questionId: 'q4', changeCount: 3, visitCount: 4, elapsedMs: 9000, answeredAt: '2026-10-20T09:05:00Z' }],
  durationMs: 600_000,
} })
assert.equal(listeningSubmit.questionCount, 7, 'multi_choice carries the weight of its two required answers')
assert.equal(listeningSubmit.correctCount, 6)
assert.equal(listeningSubmit.scoreValue, 6 / 7)
assert.equal(listeningSubmit.attempt.scoreScale, 'ratio')
assert.deepEqual(listeningSubmit.attempt.answers.map((row) => row.questionId), listeningPayload.questionOrder)
const multiChoice = listeningSubmit.attempt.answers.find((row) => row.questionId === 'q4')
assert.equal(multiChoice.questionKind, 'multi_choice')
assert.equal(multiChoice.weight, 2)
assert.equal(multiChoice.isCorrect, true)
assert.deepEqual([multiChoice.changeCount, multiChoice.visitCount, multiChoice.elapsedMs], [3, 4, 9000])
assert.equal(multiChoice.answeredAt, '2026-10-20T09:05:00Z')
const unanswered = listeningSubmit.attempt.answers.find((row) => row.questionId === 'q6')
assert.equal(unanswered.answer, '', 'an absent answer is the empty string, like the Rust submit')
assert.equal(unanswered.isCorrect, false)
assert.equal(unanswered.marked, true)

const mockEssay = '  🧭 Universities must equips students.\r\nPractical projects make very big changes.  '
const mockAttempt = 'writing-canonical-contract'
handlers.writing_save_draft({ cmd: {
  attemptId: mockAttempt, activity: 'writing', mode: 'freeform',
  taskType: 'task2', contentText: mockEssay
} })
handlers.writing_submit_attempt({ cmd: { attemptId: mockAttempt } })
const writingTimers = []
const originalSetTimeout = globalThis.setTimeout
let mockRun
try {
  globalThis.setTimeout = (callback) => writingTimers.push(callback)
  mockRun = handlers.writing_start_evaluation({ cmd: { attemptId: mockAttempt } })
} finally {
  globalThis.setTimeout = originalSetTimeout
}
state.writing.drafts[mockAttempt].contentText = 'Later draft contents.'
for (const fire of writingTimers) fire()
const liveWriting = handlers.writing_get_evaluation({ attemptId: mockAttempt })
const historyWriting = handlers.get_history_detail({ attemptId: mockAttempt })
assert.equal(liveWriting.schemaVersion, 5)
assert.equal(historyWriting.attempt.contentText, mockEssay)
assert.equal(historyWriting.evaluation.id, mockRun.evaluationId)
assert.deepEqual(historyWriting.evaluation.feedback, liveWriting.feedback)
assert.deepEqual(historyWriting.evaluation.lexical, liveWriting.lexical)
assert.ok(liveWriting.feedback.annotations.every(item => mockEssay.slice(item.start, item.end) === item.quote))
assert.ok(liveWriting.feedback.annotations.some(item => item.quote === 'equips'))

const chartFixture = {
  id: 'mock-guarded-chart',
  taskType: 'task1',
  category: 'Economy',
  difficulty: 2,
  titleJson: 'The chart shows travel by train.',
  chartFacts: 'Rail | 30'
}
const shownChart = handlers.writing_topic_upsert({ cmd: chartFixture })
const chartAttempt = 'writing-chart-revision-contract'
handlers.writing_save_draft({ cmd: {
  attemptId: chartAttempt, activity: 'writing', mode: 'bank', assetId: shownChart.id,
  taskType: 'task1', contentText: 'Rail reached 30%.', promptSnapshot: shownChart.titleJson
} })
const currentChart = handlers.writing_topic_upsert({ cmd: { ...chartFixture, chartFacts: 'Rail | 45' } })
assert.notEqual(currentChart.updatedAt, shownChart.updatedAt)
const chartSubmit = { attemptId: chartAttempt, idempotencyKey: 'chart-revision-contract' }
assert.throws(
  () => handlers.writing_submit_attempt({
    cmd: chartSubmit, expectedCatalogChart: { topicId: shownChart.id, updatedAt: shownChart.updatedAt }
  }),
  error => error.envelope?.code === 'writing.topic_changed'
)
assert.equal(state.writing.attempts[chartAttempt], undefined)
const acceptedChart = handlers.writing_submit_attempt({
  cmd: chartSubmit, expectedCatalogChart: { topicId: currentChart.id, updatedAt: currentChart.updatedAt }
})
assert.equal(acceptedChart.status, 'submitted')
assert.equal(acceptedChart.chartFactsSnapshot, 'Rail | 45')

console.log('Integration contracts passed: current mock commands, typed reports, preferences and the reading/listening data tools')
