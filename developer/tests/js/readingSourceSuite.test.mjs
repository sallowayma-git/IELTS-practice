import assert from 'node:assert/strict'
import { test } from 'node:test'
import { readFileSync } from 'node:fs'
import { createRequire } from 'node:module'
import { t } from '../../../apps/writing-vue/src/i18n/index.js'
import { announceRecoveredDraft, endSuite, isSuitePartSent, isSuiteSubmissionCommitted } from '../../../apps/writing-vue/src/modules/practice-library/suiteLock.js'
import { usePracticeSuite } from '../../../apps/writing-vue/src/modules/practice-library/usePracticeSuite.js'
import { suiteWorkflow } from '../../../apps/writing-vue/src/api/commands.js'
import { startSuite } from '../../../apps/writing-vue/src/modules/practice-library/startSuite.js'

const require = createRequire(new URL('../../../apps/writing-vue/package.json', import.meta.url))
const vue = require('vue'), ts = require('typescript')
const read = path => readFileSync(new URL(`../../../apps/writing-vue/src/${path}`, import.meta.url), 'utf8').replace(/\r\n/g, '\n')
const compiled = ts.transpileModule(read('modules/practice-reading/useReadingModeFlow.ts'),
  { compilerOptions: { module: ts.ModuleKind.CommonJS, target: ts.ScriptTarget.ES2022 } }).outputText

function flowModule(mocks) {
  const exports = {}
  new Function('require', 'exports', compiled)(name => name.endsWith('/i18n/index.js') ? { t } : mocks[name], exports)
  return exports.useReadingModeFlow
}

const assets = ['jiufen-native-a', 'local-b', 'local-c']
const session = (flowMode, submitted = [], status = 'active') => ({
  sessionId: 'suite', updatedAt: 'v2', activity: 'reading', status, flowMode, workflow: {}, currentIndex: 0,
  sequence: assets.map((assetId, index) => ({ assetId, index, attemptId: `reading-suite-p${index + 1}`,
    status: submitted.includes(index) ? 'submitted' : 'active' }))
})

// A mixed set on its local second passage.
function mixedFlow(flowMode, replies) {
  const sent = [], routes = [], readOnly = [], reviews = []
  const noop = () => {}
  const useReadingModeFlow = flowModule({
    vue,
    '@/api/tauri-bridge.js': { isTauriRuntime: () => true },
    '../practice-library/suiteLock.js': { isSuiteSubmissionCommitted },
    '@/api/commands.js': { suiteWorkflow },
    '@/api/modes-repository.js': {},
    './readingModeFlowCore.js': {}
  })
  const options = {
    router: { replace: async route => { routes.push(route) } },
    buildPersistedQuestionTimeline: () => [],
    buildRevisions: () => ({ q1: { answer: 'B', elapsedMs: 5 } }),
    loadSourceSubmission: async attemptId => ({ attemptId, answers: {}, duration: 3 }),
    loadSourceReview: () => reviews.push(true),
    assetSource: { id: 'local-b' }, submission: vue.ref(null), suiteSession: vue.ref(session(flowMode)),
    submitting: vue.ref(false), leaving: vue.ref(false), submitError: vue.ref(''), snapshotMessage: vue.ref(''),
    suiteSubmitFailed: vue.ref(false),
    activeSuiteSessionId: 'suite', canSubmit: true, reviewMode: false,
    flushDraft: async () => true, snapshotHighlights: () => [], snapshotAnswerMap: () => ({}),
    buildQuestionTimelineLite: () => [], getPracticeTimerSnapshot: () => ({}),
    resolvePracticeTiming: () => ({ startTimeMs: 1, endTimeMs: 2, effectiveEndTimeMs: 2, duration: 1 }),
    getCurrentScrollY: () => 0, flushActiveQuestionVisit: noop, stopPracticeTimer: noop, startPracticeTimer: noop,
    setPracticeTimerElapsedSeconds: noop, setReadingCoachOpen: noop, assignAnswer: noop, syncDomAnswers: noop,
    setReadOnlyDomControls: value => readOnly.push(value), restoreHighlightsFromRecords: noop
  }
  options.practiceSuite = usePracticeSuite({
    activity: 'reading', suiteId: () => 'suite', assetId: () => 'local-b', session: options.suiteSession
  }, { ...suiteWorkflow, submit: async args => { sent.push(args); return replies.shift() } })
  return { flow: useReadingModeFlow(options), options, sent, routes, readOnly, reviews }
}

test('a mixed set keeps its local passage revisions and inline review', async () => {
  const state = mixedFlow('stationary', [{ suite: session('stationary', [1]),
    submitted: [{ assetId: 'local-b', attemptId: 'reading-suite-p2' }], failed: null }])
  await state.flow.submitAnswers()
  assert.deepEqual(state.sent, [{ suiteId: 'suite', assetId: 'local-b', expectedUpdatedAt: 'v2', revisions: { q1: { answer: 'B', elapsedMs: 5 } } }])
  assert.equal(state.options.submission.value.attemptId, 'reading-suite-p2')
  assert.equal(state.reviews.length, 1)
})

test('a simulation with answers at the source stays locked until a retry books it', async () => {
  const held = { ...session('simulation'), sentAssetIds: ['jiufen-native-a'] }
  const state = mixedFlow('simulation', [
    { suite: held, submitted: [], failed: { assetId: 'local-c', category: 'P3', message: 'offline' } },
    { suite: { ...session('simulation', [0, 1, 2], 'completed'), sentAssetIds: [] }, submitted: [], failed: null }
  ])
  await state.flow.submitAnswers()
  assert.match(state.options.submitError.value, /P3.*offline/)
  assert.deepEqual(state.routes, [])
  assert.equal(state.options.suiteSubmitFailed.value, true)
  // Read back from the session, so the lock is still there after reopening the page.
  const reopened = JSON.parse(JSON.stringify(state.options.suiteSession.value))
  for (const assetId of assets) assert.equal(isSuitePartSent(reopened, assetId), true)
  await state.flow.submitAnswers()
  assert.equal(state.options.suiteSubmitFailed.value, false)
  assert.deepEqual(state.sent, Array(2).fill({ suiteId: 'suite', assetId: null, expectedUpdatedAt: 'v2', revisions: undefined }))
  assert.equal(state.routes[0].name, 'PracticeReadingSuiteReview')
  assert.equal(isSuitePartSent(state.options.suiteSession.value, assets[0]), false)
})

test('a send that never left keeps the set editable, and one part mode freezes only that part', () => {
  const unsent = { ...session('simulation'), sentAssetIds: [] }
  assert.equal(isSuitePartSent(unsent, assets[0]), false)
  assert.equal(isSuitePartSent(session('simulation'), assets[0]), false, 'an older reply has no list')
  const classic = { ...session('classic'), sentAssetIds: ['jiufen-native-a'] }
  assert.deepEqual(assets.map(assetId => isSuitePartSent(classic, assetId)), [true, false, false])
})

test('a set whose results cannot be fetched is ended only after a second confirmation', async () => {
  const refusal = Object.assign(new Error('结果还没取回'), { code: 'modes.suite_unsettled' })
  const asked = []
  await endSuite({ sessionId: 'local' }, { confirm: message => { asked.push(message); return false }, cancel: async () => assert.fail('declined') })
  assert.deepEqual(asked, [t('reading.ending-this-set-stops-further-answers')], 'a local set mentions no source')
  for (const [answers, forces, ended] of [
    [[true, true], [false, true], 'cancelled'],
    [[true, false], [false], null],
    [[false], [], null]
  ]) {
    const calls = [], asked = [...answers]
    const result = await endSuite({ sessionId: 'suite', updatedAt: 'v1', sentAssetIds: ['jiufen-native-a'] }, {
      confirm: () => asked.shift(),
      cancel: async (id, force, observed) => {
        assert.deepEqual(observed, { expectedUpdatedAt: 'v1', expectedSentAssetIds: ['jiufen-native-a'] })
        calls.push(force)
        if (!force) throw refusal
        return { sessionId: id, status: 'cancelled' }
      }
    })
    assert.deepEqual(calls, forces)
    assert.equal(result?.status ?? null, ended)
  }
  await assert.rejects(endSuite({ sessionId: 'suite' }, {
    confirm: () => true, cancel: async () => { throw new Error('offline') }
  }), /offline/)
})

test('ending a set restores the Jiufen sign-in first, only when answers are at the source', async t_ => {
  const previous = globalThis.window
  t_.after(() => { if (previous === undefined) delete globalThis.window; else globalThis.window = previous })
  const refusal = Object.assign(new Error('结果还没取回'), { code: 'modes.suite_unsettled' })
  for (const [sentAssetIds, restored, commands, hinted] of [
    [['jiufen-native-a'], true, ['jiufen_is_connected', 'jiufen_restore', 'cancel'], false],
    [['jiufen-native-a'], false, ['jiufen_is_connected', 'jiufen_restore', 'cancel'], true],
    [['jiufen-native-a'], 'offline', ['jiufen_is_connected', 'jiufen_restore', 'cancel'], true],
    [[], false, ['cancel'], false]
  ]) {
    const calls = [], asked = []
    globalThis.window = { __TAURI_INTERNALS__: { invoke: async command => {
      calls.push(command)
      if (command === 'jiufen_is_connected') return false
      if (restored === 'offline') throw new Error('offline')
      return restored
    } } }
    await endSuite({ sessionId: 'suite', sentAssetIds }, {
      confirm: message => { asked.push(message); return true },
      cancel: async (id, force) => {
        if (!force) calls.push('cancel')
        if (!force && sentAssetIds.length) throw refusal
        return { sessionId: id, status: 'cancelled' }
      }
    })
    assert.deepEqual(calls, commands)
    assert.equal(asked.some(message => message.includes(t('reading.suite-end-sign-in'))), hinted)
  }
})

test('edits kept as a single-paper draft are announced', () => {
  const shown = []
  announceRecoveredDraft({ submitted: [{ assetId: 'a' }] }, message => shown.push(message))
  announceRecoveredDraft({ submitted: [{ assetId: 'a', recoveredDraftId: 'd' }] }, message => shown.push(message))
  assert.deepEqual(shown, [t('reading.suite-recovered-draft')])
})

test('a retry after a lost start reply asks for the same composed suite', async t => {
  const previous = globalThis.window
  const calls = []
  let fail = true
  globalThis.window = { __TAURI_INTERNALS__: { invoke: async (command, args) => {
    calls.push([command, args])
    if (command === 'suite_prepare') return { sequence: [], passages: [] }
    if (fail) { fail = false; throw new Error('lost') }
    return { sessionId: 'suite', sequence: [{ assetId: 'local-b' }] }
  } } }
  t.after(() => { if (previous === undefined) delete globalThis.window; else globalThis.window = previous })
  const pending = {}, pushed = []
  const run = () => startSuite(pending, { activity: 'reading', flowMode: 'classic',
    router: { push: async route => pushed.push(route) }, selections: [{ provider: 'local', assetId: 'local-b' }] })
  await assert.rejects(run())
  await run()
  assert.deepEqual(calls.map(([name]) => name), ['suite_prepare', 'suite_start', 'suite_start'])
  assert.deepEqual(calls[0][1].cmd.sequence, [{ assetId: 'local-b' }])
  assert.equal(calls[1][1].cmd.idempotencyKey, calls[2][1].cmd.idempotencyKey)
  assert.equal(pushed[0].name, 'PracticeReading')
})

test('the suite overview hides scores only while a simulation is still running', () => {
  const source = read('views/PracticeReadingSuitePage.vue')
  const start = source.indexOf('const scoresWithheld =')
  const line = source.slice(start, source.indexOf('\n', start))
  const format = source.slice(source.indexOf('function formatPassageScore'), source.indexOf('</script>'))
  const suite = vue.ref(session('simulation', [0]))
  const ended = source.slice(source.indexOf('const ended ='), source.indexOf('\n', source.indexOf('const ended =')))
  const api = new Function('computed', 'suite', 'listening', 't',
    `${line}\n${ended}\n${format}\nreturn { scoresWithheld, formatPassageScore }`)(vue.computed, suite, vue.ref(false), t)
  const entry = { scoreInfo: { correct: 9, totalQuestions: 13, percentage: 69 } }
  assert.equal(api.scoresWithheld.value, true)
  assert.doesNotMatch(api.formatPassageScore(entry), /9\/13/)
  for (const status of ['cancelled', 'interrupted']) {
    suite.value = session('simulation', [0], status)
    assert.equal(api.scoresWithheld.value, false)
    assert.match(api.formatPassageScore({ ...entry, status: 'submitted' }), /9\/13/)
    assert.equal(api.formatPassageScore({ status: 'pending' }), t('reading.suite-part-unfinished'))
  }
  suite.value = session('simulation', [0, 1, 2], 'completed')
  assert.match(api.formatPassageScore(entry), /9\/13/)
})

test('a whole-set submission asks before sending blank answers, and only then', async t_ => {
  const previous = globalThis.window
  t_.after(() => { if (previous === undefined) delete globalThis.window; else globalThis.window = previous })
  for (const [answer, auto, asked, sends] of [[false, false, 1, 0], [true, false, 1, 1], [false, true, 0, 1]]) {
    const questions = []
    globalThis.window = { confirm: message => { questions.push(message); return answer } }
    const state = mixedFlow('simulation', [{ suite: session('simulation', [0, 1, 2], 'completed'), submitted: [], failed: null }])
    let resumes = 0
    Object.assign(state.options, { unansweredInSet: () => 4, getPracticeTimerSnapshot: () => ({ running: true }),
      startPracticeTimer: () => resumes++ })
    await state.flow.submitAnswers(false, auto)
    assert.deepEqual(questions, Array(asked).fill(t('listening.suite-unanswered', { p0: 4 })))
    assert.equal(state.sent.length, sends)
    assert.equal(resumes, sends ? 0 : 1, 'a declined submission runs the clock again')
    assert.equal(state.options.submitting.value, false)
  }
})

test('blank answers are counted for an unsent whole set only', () => {
  const page = read('views/PracticeReadingPage.vue')
  const body = page.match(/^function unansweredInSet\([\s\S]*?^\}/m)[0]
  const count = ({ flowMode = 'simulation', allowSubmitAll = false, sent = false, expired = false, whole = false }) =>
    new Function('suiteSession', 'suiteSent', 'timerExpired', `${body}; return unansweredInSet`)(
      vue.ref({ flowMode, allowSubmitAll, sequence: [{ status: 'submitted' }, { status: 'active' }, { status: 'pending' }],
        workflow: { passages: [0, 1, 2].map(i => ({ questionCount: 13, answeredCount: i })) } }),
      vue.ref(sent), vue.ref(expired))(whole)
  assert.equal(count({}), 23)
  assert.equal(count({ flowMode: 'classic', allowSubmitAll: true, whole: true }), 23)
  assert.equal(count({ flowMode: 'classic' }), 0, 'a single passage is not asked about')
  assert.equal(count({ sent: true }), 0)
  assert.equal(count({ expired: true }), 0)
})

test('leaving reading goes to history, then the set, then the reading library', () => {
  const page = read('views/PracticeReadingPage.vue')
  const lines = page.slice(page.indexOf('const returnRoute ='), page.indexOf('const replaySessionId ='))
  const exit = (history, suiteId) => {
    const { returnRoute, returnLabel } = new Function('computed', 'historyBack', 'activeSuiteSessionId', 'vocabularySourceMode', 't',
      `${lines}; return { returnRoute, returnLabel }`)(vue.computed, vue.ref(history), vue.ref(suiteId), vue.ref(false), t)
    return [returnRoute.value, returnLabel.value]
  }
  assert.deepEqual(exit(null, ''), [{ name: 'PracticeLibrary' }, t('reading.back-to-the-reading-library')])
  assert.deepEqual(exit(null, 'suite'),
    [{ name: 'PracticeReadingSuite', params: { sessionId: 'suite' } }, t('reading.back-to-the-set')])
  assert.deepEqual(exit('/history', 'suite'), ['/history', t('reading.back-to-history')])
})
