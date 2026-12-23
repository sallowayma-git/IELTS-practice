import { t } from '../../../apps/writing-vue/src/i18n/index.js'
import { usePracticeSuite } from '../../../apps/writing-vue/src/modules/practice-library/usePracticeSuite.js'
import { suiteWorkflow } from '../../../apps/writing-vue/src/api/commands.js'
import { archivedSession, archivedLocation } from '../../../apps/writing-vue/src/api/archived-reading.js'
import { restartSuite } from '../../../apps/writing-vue/src/modules/practice-library/startSuite.js'
import { isSuiteSubmissionCommitted } from '../../../apps/writing-vue/src/modules/practice-library/suiteLock.js'
import assert from 'node:assert/strict'
import { test } from 'node:test'
import { readFileSync } from 'node:fs'
import { createRequire } from 'node:module'
const require = createRequire(new URL('../../../apps/writing-vue/package.json', import.meta.url))
const vue = require('vue'), ts = require('typescript')
const source = readFileSync(new URL('../../../apps/writing-vue/src/modules/practice-reading/useReadingModeFlow.ts', import.meta.url), 'utf8')
const compiled = ts.transpileModule(source, { compilerOptions:{module:ts.ModuleKind.CommonJS,target:ts.ScriptTarget.ES2022} }).outputText

const reviewPage = readFileSync(new URL('../../../apps/writing-vue/src/views/PracticeReadingSuiteReviewPage.vue', import.meta.url), 'utf8')
  .split('<script setup>')[1].split('</script>')[0].replace(/^import [^\n]*\n/gm, '')
const practicePage = readFileSync(new URL('../../../apps/writing-vue/src/views/PracticeReadingPage.vue', import.meta.url), 'utf8')

async function mountReview() {
  const scope = vue.effectScope()
  const route = vue.reactive({ query: { part: '0', question: 'q1' } })
  const renders = [], scrolls = [], focuses = []
  let mount, unmount
  const helpers = {}
  const ids = readFileSync(new URL('../../../apps/writing-vue/src/modules/practice-reading/readingQuestionIds.ts', import.meta.url), 'utf8')
  new Function('exports', ts.transpileModule(ids, {
    compilerOptions: { module: ts.ModuleKind.CommonJS, target: ts.ScriptTarget.ES2022 }
  }).outputText)(helpers)
  const page = scope.run(() => new Function('deps', `with (deps) {
    ${reviewPage}
    return { workspace, pageReady, selectPart, jump }
  }`)({
    ...vue, ...helpers, t,
    defineProps: () => ({ sessionId: 'suite' }),
    useRoute: () => route,
    useRouter: () => ({ replace: ({ query }) => { route.query = query } }),
    onMounted: fn => { mount = fn },
    onBeforeUnmount: fn => { unmount = fn },
    nextTick: () => new Promise(resolve => renders.push(resolve)),
    suiteWorkflow: {
      review: async () => ({
        suite: { status: 'active' },
        passages: [0, 1, 2].map(i => ({
          entry: { attemptId: 'a' + i, assetId: 'p' + i },
          detail: { attempt: { answers: [] } }, resourceAvailable: i !== 2
        }))
      }),
      compare: async () => ({ attempts: [] })
    }
  }))
  const pane = name => ({ scrollTop: 0, scrollTo: (_, top) => scrolls.push([name, top]) })
  const panes = { '#left': pane('left'), '#right': pane('right') }
  page.workspace.value = vue.markRaw({
    querySelector: selector => panes[selector],
    querySelectorAll: selector => selector.includes('data-review-question-id')
      ? ['q1', 'q2', 'q3'].map(id => ({
        dataset: { reviewQuestionId: id }, getAttribute: () => null,
        scrollIntoView: () => scrolls.push([route.query.part, id])
      })) : []
  })
  await mount()
  await vue.nextTick()
  return {
    ...page, route, panes, scrolls, focuses, renders,
    ready: index => page.pageReady({ attemptId: 'a' + index, focus: id => focuses.push(id) }),
    async render() {
      for (const resolve of renders.splice(0)) resolve()
      await vue.nextTick()
    },
    leave() { unmount(); scope.stop() }
  }
}

test('only the final suite navigation scrolls after rapid passage and question changes', async () => {
  const page = await mountReview()
  assert.equal(page.renders.length, 0, 'the embedded reader must be ready')
  page.ready(0)
  await vue.nextTick()
  page.jump({ part: 1, answer: { questionId: 'q2' } })
  await vue.nextTick()
  page.ready(0)
  await vue.nextTick()
  assert.equal(page.renders.length, 1, 'ignore readiness from the previous reader')
  page.ready(1)
  await vue.nextTick()
  page.selectPart(undefined, 'q3')
  await vue.nextTick()
  await page.render()
  assert.deepEqual(page.scrolls, [['1', 'q3']])
  assert.deepEqual(page.focuses, ['q3'])
  page.selectPart(1, 'q3')
  await vue.nextTick()
  await page.render()
  assert.equal(page.scrolls.length, 2, 'the same question can be centred again exactly once')
  page.selectPart(2, 'q1')
  await vue.nextTick()
  await page.render()
  assert.deepEqual(page.scrolls.at(-1), ['2', 'q1'], 'the fallback needs no reader event')
  page.leave()
})

test('return restores both panes, and leaving cancels a scheduled position restore', async () => {
  const page = await mountReview()
  page.ready(0)
  await vue.nextTick()
  await page.render()
  page.panes['#left'].scrollTop = 241
  page.panes['#right'].scrollTop = 69
  page.selectPart(1, 'q2')
  await vue.nextTick()
  page.ready(1)
  await vue.nextTick()
  page.route.query = { part: '0' }
  await vue.nextTick()
  page.ready(0)
  await vue.nextTick()
  await page.render()
  assert.deepEqual(page.scrolls, [['0', 'q1'], ['left', 241], ['right', 69]])
  page.selectPart(1)
  await vue.nextTick()
  page.ready(1)
  await vue.nextTick()
  assert.equal(page.renders.length, 1)
  page.leave()
  await page.render()
  assert.equal(page.scrolls.length, 3)
  assert.doesNotMatch(reviewPage, /setTimeout|document\.querySelector/)
})

test('reader waits for preferences and coalesces a route change into one asset load', async () => {
  const start = practicePage.indexOf('const practiceLoadKey =')
  const end = practicePage.indexOf('function startCurrentRevision()', start)
  assert.ok(start > 0 && end > start)
  const scope = vue.effectScope()
  const props = vue.reactive({ assetId: 'p1', sessionId: 'a1' })
  const query = vue.reactive({})
  const practicePreferencesReady = vue.ref(false)
  const calls = []
  scope.run(() => new Function('deps', `with (deps) { ${practicePage.slice(start, end)} }`)({
    watch: vue.watch, props, practicePreferencesReady,
    activeSuiteSessionId: vue.ref('suite'), activeEndlessSessionId: vue.ref(''),
    vocabularySourceMode: vue.ref(false), requestedDraftAttemptId: vue.ref(''),
    readRouteQueryValue: key => query[key],
    loadAsset: () => calls.push([props.assetId, props.sessionId, query.mode])
  }))
  props.assetId = 'p2'
  await vue.nextTick()
  assert.deepEqual(calls, [])
  practicePreferencesReady.value = true
  await vue.nextTick()
  props.assetId = 'p3'
  props.sessionId = 'a3'
  query.mode = 'classic'
  await vue.nextTick()
  query.question = 'q2'
  await vue.nextTick()
  assert.deepEqual(calls, [['p2', 'a1', undefined], ['p3', 'a3', 'classic']])
  scope.stop()
})

test('a standalone review cannot restore its viewport over a newer reader', () => {
  const start = practicePage.indexOf('let submittedViewportFrame =')
  const end = practicePage.indexOf('function resetAttemptMetadata()', start)
  assert.ok(start > 0 && end > start)
  const frames = new Map(), scrolls = []
  let frame = 0
  const state = {
    assetLoadGeneration: 1, pageAlive: vue.ref(true),
    window: {
      requestAnimationFrame(callback) { frames.set(++frame, callback); return frame },
      cancelAnimationFrame(id) { frames.delete(id) },
      scrollTo(_, top) { scrolls.push(top) }
    }
  }
  const viewport = new Function('state', `with (state) {
    ${practicePage.slice(start, end)}
    return { restoreSubmittedViewport, cancelSubmittedViewport }
  }`)(state)
  viewport.restoreSubmittedViewport({ scrollY: 45 })
  viewport.restoreSubmittedViewport({ scrollY: 100 })
  assert.equal(frames.size, 1)
  state.assetLoadGeneration++
  frames.get(frame)()
  frames.delete(frame)
  assert.deepEqual(scrolls, [])
  viewport.restoreSubmittedViewport({ scrollY: 123 })
  viewport.cancelSubmittedViewport()
  assert.equal(frames.size, 0)
  assert.match(practicePage, /onBeforeUnmount\(\(\) => \{\s*stopSelectionWatch\(\)\s*cancelSubmittedViewport\(\)/)
  assert.match(practicePage, /if \(!props\.embeddedSuiteReview\) restoreSubmittedViewport/)
})

function archiveFixture() {
  return { id: 'old', status: 'active', updatedAt: 'v1', slots: ['P1', 'P2', 'P3'].map((part, index) => ({
    part, status: 'ready', provider: index === 1 ? 'local' : 'jiufen', assetId: 'unit-' + index,
    title: part + ' original', fingerprint: 'saved-' + index,
    displayMap: { q1: (index * 3 + 1) + '–' + (index * 3 + 2), q2: String(index * 3 + 3) },
    payload: { questionOrder: ['q1', 'q2'], questionDisplayMap: { q1: '1–2', q2: '3' } },
    answers: { q1: ['A', 'B'], q2: 'stored answer' }, durationMs: 99
  })) }
}

function withHost(t, invoke) {
  const previous = globalThis.window
  globalThis.window = { __TAURI_INTERNALS__: { invoke } }
  t.after(() => { if (previous === undefined) delete globalThis.window; else globalThis.window = previous })
}

test('a saved part of an unfinished set opens the original review with its global numbering', async t => {
  const record = archiveFixture()
  Object.assign(record.slots[1], {
    status: 'completed', correct: 2, total: 3,
    review: { answerKey: { q2: 'real answer' }, rows: [{ questionId: 'Q2', isCorrect: false }] }
  })
  record.slots[2].status = 'submitting'
  const route = archivedLocation(record.id, { part: 'P2', question: 'q2', from: 'history' }, true)
  assert.equal(route.name, 'PracticeReadingSuiteReview')
  assert.deepEqual(route.query, { part: '1', question: 'q2', from: 'history', suiteSessionId: 'archive-old' })
  withHost(t, async (name, args) => {
    assert.equal(name, 'online_suite_get')
    assert.deepEqual(args, { suiteId: 'old', fillMissing: false })
    return record
  })
  const { suite, passages } = await suiteWorkflow.review(route.params.sessionId)
  const saved = passages[1]
  assert.deepEqual(saved.displayMap, { q1: '4–5', q2: '6' })
  assert.equal(saved.entry.snapshot.asset.fingerprint, 'saved-1')
  assert.equal(saved.entry.snapshot.asset.payload.answerKey.q2, 'real answer')
  assert.equal(saved.detail.attempt.answers[1].isCorrect, false)
  assert.equal(saved.detail.attempt.answers[1].answer, 'stored answer')
  assert.equal(saved.detail.attempt.suiteId, suite.sessionId)
  assert.equal(passages[0].detail, null)
  assert.deepEqual(suite.sentAssetIds, [passages[2].entry.assetId])
  assert.equal(suite.canAnnotate, false)
  assert.equal(suite.canCancel, false)
  const run = usePracticeSuite({ activity: 'reading', suiteId: () => suite.sessionId,
    session: vue.ref(suite), assetId: () => suite.sequence[0].assetId })
  const next = await run.switchPart(1, 'q2')
  assert.equal(next.name, 'PracticeReadingSuiteReview')
  assert.equal(next.query.part, '1')
  assert.equal(next.query.question, 'q2')
})

test('incomplete snapshots leave saved parts usable and only reload on explicit request', async t => {
  const record = archiveFixture()
  Object.assign(record.slots[1], { status: 'failed', payload: null, error: 'timeout' })
  Object.assign(record.slots[2], { status: 'waiting', payload: null })
  const flags = []
  withHost(t, async (name, args) => {
    assert.equal(name, 'online_suite_get')
    flags.push(args.fillMissing)
    return args.fillMissing ? archiveFixture() : record
  })
  const run = usePracticeSuite({ activity: 'reading', suiteId: () => 'archive-old', assetId: () => 'archive-old-P1' })
  await run.load()
  assert.equal(run.canOpen(0), true)
  assert.equal(run.canOpen(1), false)
  assert.equal(run.session.value.allowSubmitAll, false)
  assert.equal(run.sequence.value[1].loadError, 'timeout')
  const ready = await suiteWorkflow.get('archive-old', { fillMissing: true })
  assert.equal(ready.allowSubmitAll, true)
  assert.deepEqual(flags, [false, true])
})

for (const whole of [false, true]) {
  test('the shared reader saves only the current part time and submits a versioned archive ' + (whole ? 'set' : 'part'), async t => {
    const record = archiveFixture()
    const calls = []
    withHost(t, async (name, args) => {
      calls.push(name)
      if (name === 'online_suite_get') return record
      if (name === 'online_suite_save') {
        assert.equal(args.durationMs, 299)
        assert.equal(args.expectedUpdatedAt, 'v1')
        assert.equal(args.part, 'P2')
        assert.equal(args.answers.q2, 'stored answer')
        return 'v2'
      }
      assert.equal(name, 'online_suite_submit')
      assert.deepEqual(args, { suiteId: 'old', part: whole ? null : 'P2', expectedUpdatedAt: 'v2' })
      for (const slot of record.slots) {
        if (whole || slot.part === args.part) Object.assign(slot, { status: 'completed', review: {}, correct: 1, total: 3 })
      }
      if (whole) Object.assign(record, { status: 'completed', correct: 3, total: 9 })
      return { suite: record, failed: null }
    })
    const run = usePracticeSuite({ activity: 'reading', suiteId: () => 'archive-old', assetId: () => 'archive-old-P2',
      readTimer: () => ({ anchorMs: 1000, pausedAtMs: 1507, pausedOffsetMs: 10 }) })
    await run.load()
    assert.equal(run.session.value.currentIndex, 1)
    assert.equal(run.entry.value.snapshot.detail.attempt.answers[1].answer, 'stored answer')
    await run.save({ assetId: run.entry.value.assetId, answers: record.slots[1].answers })
    assert.equal(run.session.value.workflow.elapsedMs, 497)
    await run.grade(undefined, whole)
    assert.equal(run.afterSubmit().name, whole ? 'PracticeReadingSuiteReview' : 'PracticeReading')
    assert.deepEqual(calls, ['online_suite_get', 'online_suite_save', 'online_suite_submit'])
  })
}

for (const part of ['P1', 'P3']) {
  test('an archive hand-in reports the failed part even from ' + part + ' and resumes the same set', async t => {
    const record = archiveFixture()
    const failed = { category: 'P2', message: 'offline' }
    let calls = 0
    withHost(t, async (name, args) => {
      if (name === 'online_suite_get') return structuredClone(record)
      assert.equal(name, 'online_suite_submit')
      assert.equal(args.part, null)
      assert.equal(args.expectedUpdatedAt, calls ? 'v2' : 'v1')
      if (!calls++) {
        Object.assign(record.slots[0], { status: 'completed', review: {}, correct: 1, total: 3 })
        record.slots[1].status = 'submitting'
        record.updatedAt = 'v2'
        return { suite: structuredClone(record), failed }
      }
      for (const slot of record.slots.slice(1)) Object.assign(slot, { status: 'completed', review: {}, correct: 1, total: 3 })
      Object.assign(record, { status: 'completed', correct: 3, total: 9 })
      return { suite: record, failed: null }
    })
    const run = usePracticeSuite({ activity: 'reading', suiteId: () => 'archive-old', assetId: () => 'archive-old-' + part })
    await run.load()
    assert.deepEqual(await run.grade(undefined, true), failed)
    assert.equal(run.outdated.value, false)
    assert.equal(run.sequence.value[0].status, 'submitted')
    assert.deepEqual(run.session.value.sentAssetIds, ['archive-old-P2'])
    assert.equal(await run.grade(undefined, true), null)
    assert.equal(run.afterSubmit().name, 'PracticeReadingSuiteReview')
  })
}

test('a lost whole-set reply cannot be confirmed by the current part alone', async t => {
  const record = archiveFixture()
  withHost(t, async name => {
    if (name === 'online_suite_get') return structuredClone(record)
    Object.assign(record.slots[0], { status: 'completed', review: {}, correct: 1, total: 3 })
    record.updatedAt = 'v2'
    throw new Error('lost')
  })
  const run = usePracticeSuite({ activity: 'reading', suiteId: () => 'archive-old', assetId: () => 'archive-old-P1' })
  await run.load()
  await assert.rejects(run.grade(undefined, true))
  assert.equal(run.session.value.status, 'active')
  assert.equal(run.outdated.value, true)
})

test('redo of a frozen set composes an ordinary suite with the original selection and a stable start key', async t => {
  const calls = []
  withHost(t, async (name, args) => {
    calls.push(name)
    if (name === 'suite_prepare') {
      assert.equal(args.source.legacySuiteId, 'old')
      assert.deepEqual(args.source.selections.map(s => s.assetId), ['unit-0', 'unit-1', 'unit-2'])
      return { sequence: [], passages: [] }
    }
    assert.equal(args.cmd.flowMode, 'stationary')
    assert.equal(args.cmd.idempotencyKey, 'retry')
    if (calls.length === 2) throw new Error('start reply lost')
    return { sessionId: 'new', sequence: [{ assetId: 'first' }] }
  })
  const record = archiveFixture()
  for (const slot of record.slots) Object.assign(slot, { status: 'completed', review: {}, correct: 1, total: 3 })
  Object.assign(record, { status: 'completed', completedAt: '2026-10-12T11:25:00Z', correct: 3, total: 9 })
  const pending = {}
  const redo = () => restartSuite(archivedSession(record), 'retry', 'stationary', pending)
  await assert.rejects(redo())
  const target = await redo()
  assert.deepEqual(calls, ['suite_prepare', 'suite_start', 'suite_start'])
  assert.equal(target.name, 'PracticeReading')
  assert.equal(target.query.suiteSessionId, 'new')
})

for (const mode of ['simulation', 'stationary', 'classic']) {
  test(`${mode}: a committed submission with a lost response recovers before another draft write`, async () => {
    let committed = false, writes = 0, submits = 0, resumes = 0
    const routes = [], noop = () => {}
    const session = () => ({ sessionId:'suite', workflow:{version:2}, flowMode:mode,
      status: committed && mode==='simulation' ? 'completed' : 'active',
      currentIndex: committed ? 1 : 0, updatedAt: committed ? 'v2' : 'v1',
      sequence:[{assetId:'p1',status:committed?'submitted':'active',attemptId:committed?'attempt':null},
        {assetId:'p2',status:'active'}] })
    const submit = async () => { submits++; committed=true; throw new Error('IPC response lost') }
    const deps = {
      vue,
      '@/api/tauri-bridge.js':{isTauriRuntime:()=>true},
      '../practice-library/suiteLock.js':{isSuiteSubmissionCommitted},
      '@/api/commands.js':{suiteWorkflow:{submitAnswers:suiteWorkflow.submitAnswers,submit}},
      '@/api/modes-repository.js':{getSuite:async()=>({session:session()})},
      './readingModeFlowCore.js':{}
    }
    const module={exports:{}}
    new Function('require','module','exports',compiled)(name=>name.endsWith('/i18n/index.js') ? { t } : deps[name],module,module.exports)
    const options={router:{push:async ()=>assert.fail('suite recovery must replace the submitted route'),replace:async r=>{routes.push(r)}},assetSource:vue.ref({id:'p1'}),
      suiteSession:vue.ref(session()),submission:vue.ref(null),submitting:vue.ref(false),leaving:vue.ref(false),
      submitError:vue.ref(''),snapshotMessage:vue.ref(''),activeSuiteSessionId:'suite',canSubmit:true,reviewMode:false,
      flushActiveQuestionVisit:noop,stopPracticeTimer:noop,startPracticeTimer:()=>resumes++,
      flushDraft:async()=>{assert.equal(committed,false,'already committed draft was overwritten');writes++;return true},
      getPracticeTimerSnapshot:()=>({}),resolvePracticeTiming:()=>({startTimeMs:1,endTimeMs:2,effectiveEndTimeMs:2,duration:0}),
      snapshotAnswerMap:()=>({q1:'A'}),snapshotHighlights:()=>[],buildQuestionTimelineLite:()=>[],buildPersistedQuestionTimeline:()=>[],getCurrentScrollY:()=>0}
    options.practiceSuite = usePracticeSuite({
      activity: 'reading', suiteId: () => 'suite', assetId: () => 'p1', session: options.suiteSession
    }, { ...suiteWorkflow, get: async () => session(), submit })
    Object.assign(options, {
      loadSourceSubmission: async attemptId => ({ attemptId, duration: 1, answers: {} }),
      syncDomAnswers: noop, setReadingCoachOpen: noop, setReadOnlyDomControls: noop,
      restoreHighlightsFromRecords: noop, setPracticeTimerElapsedSeconds: noop
    })
    await module.exports.useReadingModeFlow(options).submitAnswers()
    assert.equal(writes,1);assert.equal(submits,1);assert.equal(resumes,0)
    assert.equal(options.submitError.value,'')
    if (mode === 'stationary') {
      assert.equal(options.submission.value.attemptId, 'attempt')
      assert.equal(routes.length, 0)
    } else {
      assert.equal(routes[0].name, mode === 'simulation' ? 'PracticeReadingSuiteReview' : 'PracticeReading')
      if (mode === 'classic') assert.equal(routes[0].params.assetId, 'p2')
    }
  })
}

test('suite review takes the canonical passage duration instead of the shared clock', async () => {
  const {mapTauriSubmissionToUi}=await import('../../../apps/writing-vue/src/modules/practice-reading/readingModeFlowCore.js')
  assert.equal(mapTauriSubmissionToUi({attempt:{durationMs:12000}}, {durationSec:95}).duration,12)
})

test('single reading replaces the practice route and only retries navigation after a saved submission', async () => {
  const deps = {
    vue,
    '@/api/tauri-bridge.js': { isTauriRuntime: () => true },
    '@/api/commands.js': {},
    '@/api/modes-repository.js': {},
    './readingModeFlowCore.js': {}
  }
  const module = { exports: {} }
  new Function('require', 'module', 'exports', compiled)(name => name.endsWith('/i18n/index.js') ? { t } : deps[name], module, module.exports)
  const submission = vue.ref(null)
  const completed = { attemptId: 'completed-attempt', assetId: 'p1', recoveredDraftId: 'preserved-draft' }
  const routes = []
  const noop = () => {}
  let writes = 0
  let submits = 0
  const options = {
    router: {
      async replace(route) {
        assert.equal(submission.value.attemptId, completed.attemptId, 'drafting must end before navigation')
        routes.push(route)
        if (routes.length === 1) return new Error('navigation blocked')
      }
    },
    assetSource: { id: 'p1' }, submission, suiteSession: vue.ref(null), submitting: vue.ref(false),
    leaving: vue.ref(false), submitError: vue.ref(''), snapshotMessage: vue.ref(''),
    canSubmit: () => !submission.value, reviewMode: false,
    flushDraft: async () => { writes++; return true },
    flushActiveQuestionVisit: noop, stopPracticeTimer: noop,
    startPracticeTimer: () => assert.fail('a saved submission must stay stopped'),
    getPracticeTimerSnapshot: () => ({}),
    resolvePracticeTiming: () => ({ startTimeMs: 1, endTimeMs: 2, effectiveEndTimeMs: 2, duration: 1 }),
    snapshotAnswerMap: () => ({ q1: 'A' }), snapshotHighlights: () => [],
    buildQuestionTimelineLite: () => [], buildPersistedQuestionTimeline: () => [], getCurrentScrollY: () => 0,
    getAttemptId: () => 'completed-attempt', submitSingleAttempt: async () => { submits++; return { submission: completed } }
  }
  const flow = module.exports.useReadingModeFlow(options)
  await flow.submitAnswers()
  assert.match(options.submitError.value, /作答已保存/)
  await flow.submitAnswers()
  await flow.openSubmittedReview()
  assert.equal(options.submitError.value, '')
  assert.equal(writes, 1)
  assert.equal(submits, 1)
  const review = { name: 'PracticeReadingReview', params: { assetId: 'p1', sessionId: 'completed-attempt' }, query: { recovered: '1' } }
  assert.deepEqual(routes, [review, review])
})

test('a completed suite can retry navigation without committing or restarting the timer', async () => {
  const suite = { sessionId: 'suite', status: 'completed' }
  let submits = 0
  let redirects = 0
  const deps = {
    vue,
    '@/api/tauri-bridge.js': { isTauriRuntime: () => true },
    '../practice-library/suiteLock.js': { isSuiteSubmissionCommitted },
    '@/api/commands.js': { suiteWorkflow: { submitAnswers: suiteWorkflow.submitAnswers, submit: async () => { submits++; return suite } } },
    '@/api/modes-repository.js': { getSuite: async () => ({ session: { status: 'active' } }) },
    './readingModeFlowCore.js': {}
  }
  const module = { exports: {} }
  new Function('require', 'module', 'exports', compiled)(name => name.endsWith('/i18n/index.js') ? { t } : deps[name], module, module.exports)
  const options = {
    router: { async replace(route) {
      assert.equal(route.name, 'PracticeReadingSuiteReview')
      if (++redirects === 1) return new Error('navigation blocked')
    } },
    assetSource: { id: 'p1' }, submission: vue.ref(null),
    suiteSession: vue.ref({ ...suite, status: 'active', workflow: {}, flowMode: 'simulation' }),
    submitting: vue.ref(false), leaving: vue.ref(false), submitError: vue.ref(''), snapshotMessage: vue.ref(''),
    activeSuiteSessionId: 'suite', canSubmit: true, reviewMode: false,
    flushDraft: async () => true, snapshotHighlights: () => [],
    flushHighlightWrites: async () => { assert.equal(submits, 0); return true },
    flushActiveQuestionVisit() {}, stopPracticeTimer() {},
    startPracticeTimer: () => assert.fail('a saved suite must stay stopped')
  }
  options.practiceSuite = usePracticeSuite({
    activity: 'reading', suiteId: () => 'suite', assetId: () => 'p1', session: options.suiteSession
  }, { ...suiteWorkflow, submit: async () => { submits++; return { suite, submitted: [] } } })
  const flow = module.exports.useReadingModeFlow(options)
  await flow.submitAnswers()
  assert.match(options.submitError.value, /整套作答已保存/)
  await flow.submitAnswers()
  await flow.openCompletedSuiteReview()
  assert.equal(options.submitError.value, '')
  assert.equal(submits, 1)
  assert.equal(redirects, 2)
})

test('a mixed reading suite needs a single review response, including restored papers', async () => {
  const calls = [], scope = vue.effectScope()
  let mount
  const sequence = [{ assetId: 'jiufen-native-r1', attemptId: 'a1' }, { assetId: 'local-p2', attemptId: 'a2' }]
  const page = scope.run(() => new Function('deps', `with (deps) {
    ${reviewPage}
    return { readingPageProps }
  }`)({
    ...vue, t,
    defineProps: () => ({ sessionId: 'suite' }),
    useRoute: () => vue.reactive({ query: {} }),
    useRouter: () => ({ replace() {} }),
    onMounted: fn => { mount = fn },
    onBeforeUnmount: () => {},
    readingCoachSettingsApi: { getEnabled: async () => false },
    suiteWorkflow: {
      review: async () => {
        calls.push(['review'])
        return { suite: { activity: 'reading', status: 'completed', aggregate: {}, sequence },
          passages: sequence.map(entry => ({ entry, detail: { attempt: { answers: [] } }, resourceAvailable: true })) }
      },
      compare: async () => ({ attempts: [] }),
      aiReview: async () => ({ messages: [] })
    },
    mapHistoryDetailToSubmission: () => ({})
  }))
  await mount()
  assert.deepEqual(calls, [['review']])
  assert.equal(page.readingPageProps.value.assetId, 'jiufen-native-r1')
  assert.equal(page.readingPageProps.value.reviewSession.sequence[0].attemptId, 'a1')
  assert.deepEqual(page.readingPageProps.value.reviewDetail.attempt.answers, [])
  scope.stop()
})
