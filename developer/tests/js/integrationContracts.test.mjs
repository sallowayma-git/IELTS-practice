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

// The updater reads raw Tauri results. Settings still consume CommandResponse.
const originalWindow = globalThis.window
const originalFetch = globalThis.fetch
try {
  globalThis.window = { location: { search: '' } }
  loadMock('tauri-mock.js')
  const invoke = window.__TAURI_INTERNALS__.invoke
  const status = await invoke('ota_check')
  assert.equal(status.configured, false)
  assert.equal(status.preparedVersion, null)
  assert.deepEqual(status.content, [])
  assert.equal(await invoke('pause_update_download'), null)
  assert.equal(await invoke('ota_content_control', { transferId: 'expired', action: 'cancel' }), false)
  await assert.rejects(invoke('ota_install_content', { onEvent: {} }), error => error === '请先检查更新。')
  await assert.rejects(invoke('install_update', { onEvent: {} }), error => error === status.message)
  await assert.rejects(invoke('restart_after_update'), error => error === '请先下载并验证更新。')
  await assert.rejects(invoke('ota_open_download_page', { index: 0, expectedVersion: '1' }), error => error === '请先检查更新。')
  const settingsFailure = await invoke('list_settings', { namespace: 'app', keys: ['temperature_mode'] })
  assert.equal(settingsFailure.ok, false)
  assert.equal(settingsFailure.error.code, 'settings.invalid_keys')

  globalThis.window = {}
  loadMock('dev-backend-client.js')
  const httpInvoke = window.__TAURI_INTERNALS__.invoke
  let payload = { __bareRejection: status.message }
  globalThis.fetch = async () => ({ ok: true, json: async () => payload })
  await assert.rejects(httpInvoke('install_update', { onEvent: {} }), error => error === status.message)
  payload = settingsFailure
  assert.deepEqual(await httpInvoke('list_settings', { namespace: 'app', keys: ['temperature_mode'] }), settingsFailure)
} finally {
  if (originalWindow === undefined) delete globalThis.window
  else globalThis.window = originalWindow
  globalThis.fetch = originalFetch
}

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

// A word has one review, whichever list it is answered or viewed under.
assert.equal(handlers.vocab_list_reviews, undefined, 'the per-list review command is retired')
const vocabWord = handlers.vocab_upsert({ cmd: { term: 'orchard', tags: ['reading'] } })
const vocabMetadata = handlers.vocab_list_metadata()
assert.equal(vocabMetadata.__bareInvoke, true)
assert.ok(Array.isArray(vocabMetadata.payload))
const answerWord = ({ itemId, grade, listId = null, requestId = crypto.randomUUID() }) => handlers.vocab_record_answer({ cmd: {
  requestId, itemId, listId, sessionId: null, recognition: grade, grade, spellingAnswer: null,
  spellingMisses: 0, skipped: false, cycleType: null, intraCycles: 0, final: true, intraGrades: [] } })
const reviewOf = id => handlers.vocab_list({}).find(row => row.id === id).review ?? null
assert.equal(reviewOf(vocabWord.id), null, 'a new word has no review')
const firstAnswer = answerWord({ itemId: vocabWord.id, grade: 3, listId: 'reading-highlights' })
assert.equal(firstAnswer.scheduled, true)
assert.equal(firstAnswer.item.review.lastGrade, 3)
assert.deepEqual(reviewOf(vocabWord.id), firstAnswer.item.review)
const sameDay = answerWord({ itemId: vocabWord.id, grade: 0, listId: 'custom' })
assert.equal(sameDay.scheduled, false, 'only the first answer of a day schedules the word')
assert.deepEqual(sameDay.item.review, firstAnswer.item.review)
assert.equal(handlers.vocab_remove_list_items({ listId: 'reading-highlights', itemId: vocabWord.id }).payload, 1)
assert.deepEqual(reviewOf(vocabWord.id), firstAnswer.item.review, 'leaving a list keeps the memory')
assert.equal(handlers.vocab_delete({ id: vocabWord.id }), true)
assert.equal(handlers.vocab_list({}).some(row => row.id === vocabWord.id), false)

const namedWord = handlers.vocab_upsert({ cmd: { term: 'vineyard', tags: ['reading'] } })
const customListSettings = { namespace: 'frontend-preferences', key: 'vocabulary-custom-lists' }
handlers.upsert_setting({ cmd: { ...customListSettings, value: [
  { id: 'list:mine', title: 'Mine', members: [namedWord.id] },
  { id: 'list:other', title: 'Other', members: [namedWord.id] },
] } })
const namedMembers = () => handlers.list_settings({ namespace: customListSettings.namespace })
  .find(row => row.key === customListSettings.key).value.map(list => list.members)
for (const listId of ['list:mine', 'list:other', 'reading-highlights']) {
  answerWord({ itemId: namedWord.id, grade: 3, listId })
}
const namedReview = reviewOf(namedWord.id)
assert.ok(namedReview, 'answers under any list schedule the one word')
assert.throws(() => handlers.vocab_remove_list_items({ listId: 'list:missing', itemId: namedWord.id }),
  error => error.envelope?.code === 'vocab.scope')
assert.equal(handlers.vocab_remove_list_items({ listId: 'list:mine', itemId: namedWord.id }).payload, 1)
assert.deepEqual(namedMembers(), [[], [namedWord.id]])
assert.equal(handlers.vocab_remove_list_items({ listId: 'list:other', itemId: null }).payload, 1)
assert.equal(handlers.vocab_remove_list_items({ listId: 'list:other', itemId: null }).payload, 0)
assert.deepEqual(namedMembers(), [[], []])
assert.deepEqual(reviewOf(namedWord.id), namedReview, 'clearing a list keeps the memory')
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
const savedPart = handlers.suite_save_passage_draft({
  cmd: { ...draftArgs, answers: { q1: firstKey }, markedQuestions: ['q2'] },
  expectedUpdatedAt: simulation.updatedAt
})
const nextPart = { ...draftArgs, nextIndex: secondPassage.index, position: { left: 50 }, timerSnapshot: simulation.timer }
const staleVersion = { expectedUpdatedAt: simulation.updatedAt }
const staleConflict = err => err.envelope?.context?.errorKind === 'conflict'
assert.throws(() => handlers.suite_save_passage_draft({ cmd: { ...draftArgs, answers: {} }, ...staleVersion }), staleConflict)
assert.throws(() => handlers.suite_save_progress({ cmd: nextPart, ...staleVersion }), staleConflict)
assert.throws(() => handlers.suite_cancel({ suiteId: simulation.sessionId, force: true, ...staleVersion }), staleConflict)
const movedPart = handlers.suite_save_progress({ cmd: nextPart, expectedUpdatedAt: savedPart.suiteSession.updatedAt })
assert.equal(handlers.suite_get({ suiteId: simulation.sessionId }).currentIndex, 1)
assert.equal(handlers.reading_get_open_draft({ assetId: firstPassage.assetId }), null)
assert.equal(handlers.reading_get_open_draft(draftArgs).attempt.answers[0].answer, firstKey)
const handIn = { suiteId: simulation.sessionId, assetId: null, expectedUpdatedAt: movedPart.updatedAt }
const handInResult = handlers.suite_submit(handIn)
const simulationDone = handInResult.suite
assert.equal(handInResult.failed, null)
assert.equal(handInResult.submitted.length, 3)
assert.deepEqual(handlers.suite_submit(handIn), handInResult)
assert.equal(simulationDone.status, 'completed')
assert.deepEqual([simulationDone.aggregate.correct, simulationDone.aggregate.totalQuestions], [1, 40])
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
    const current = handlers.suite_get({ suiteId: suite.sessionId })
    const { suite: suiteSession } = handlers.suite_submit({
      suiteId: suite.sessionId, assetId: passage.assetId, expectedUpdatedAt: current.updatedAt
    })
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

assert.throws(
  () => handlers.listening_submit_attempt({ cmd: { attemptId: 'listening-missing', assetId: 'missing', answers: {} } }),
  (error) => error.envelope.code === 'listening.error' && /listening asset not found/.test(error.message)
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
const cleanupDraft = {
  attemptId: 'cleanup-draft', mode: 'freeform', taskType: 'task1',
  contentText: 'The train share doubled.', chartFacts: 'Train | 25'
}
const beforeCleanup = handlers.writing_save_draft({ cmd: cleanupDraft })
const cleaned = { ...cleanupDraft, chartFacts: null }
const changedDraft = { ...beforeCleanup, chartFacts: 'Train | 50' }
state.writing.drafts[cleanupDraft.attemptId] = changedDraft
assert.throws(
  () => handlers.writing_save_draft({ cmd: cleaned, expectedDraft: beforeCleanup }),
  error => error.envelope?.code === 'writing.error' && /writing draft changed before cleanup/.test(error.message)
)
assert.deepEqual(handlers.writing_get_draft(cleanupDraft), changedDraft)
assert.equal(handlers.writing_save_draft({ cmd: cleaned, expectedDraft: changedDraft }).chartFacts, null)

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
