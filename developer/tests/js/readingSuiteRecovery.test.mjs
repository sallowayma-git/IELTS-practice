import { t } from '../../../apps/writing-vue/src/i18n/index.js'
import assert from 'node:assert/strict'
import { test } from 'node:test'
import { readFileSync } from 'node:fs'
import { createRequire } from 'node:module'
const require = createRequire(new URL('../../../apps/writing-vue/package.json', import.meta.url))
const vue = require('vue'), ts = require('typescript')
const source = readFileSync(new URL('../../../apps/writing-vue/src/modules/practice-reading/useReadingModeFlow.ts', import.meta.url), 'utf8')
const compiled = ts.transpileModule(source, { compilerOptions:{module:ts.ModuleKind.CommonJS,target:ts.ScriptTarget.ES2022} }).outputText

const onlineSuitePage = readFileSync(new URL('../../../apps/writing-vue/src/views/OnlineReadingSuitePage.vue', import.meta.url), 'utf8')
  .split('<script setup>')[1].split('</script>')[0].replace(/^import [^\n]*\n/gm, '')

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

function mountOnlineSuite(suite, api, { query = {}, push = async () => {} } = {}) {
  let guard, routeChanged, mounted, unmount
  const timers = new Map()
  let nextTimer = 0
  let clock = 0
  const open = new Function('deps', `
    const { computed, ref, api, mount, leave, performance } = deps
    const defineProps = () => ({ suiteId: 'suite' })
    const useRouter = () => deps.router
    const useRoute = () => deps.route
    const onMounted = mount
    const useDraftLeaveGuard = leave
    const t = key => key
    const { onBeforeUnmount, setTimeout, clearTimeout } = deps
    ${onlineSuitePage}
    return { answersForSelected: () => answersFor(selected.value), edit, selectPart, submit, restart, flush, error, retry, suite }
  `)({
    ...vue, api: { get: async () => suite, ...api }, router: { push }, route: { query },
    mount: callback => { mounted = callback },
    onBeforeUnmount: callback => { unmount = callback },
    setTimeout: (callback, delay) => {
      const id = ++nextTimer
      timers.set(id, { callback, delay })
      return id
    },
    clearTimeout: id => timers.delete(id),
    leave: (callback, changed) => { guard = callback; routeChanged = changed },
    performance: { now: () => clock }
  })
  mounted()
  return {
    ...open, guard, routeChanged, unmount, timers, elapse: value => { clock += value },
    async poll() {
      const [id, timer] = [...timers].find(([, entry]) => entry.delay === 1200)
      timers.delete(id)
      await timer.callback()
    }
  }
}

function onlineSuiteFixture() {
  return { status: 'active', slots: ['P1', 'P2'].map(part => ({
    part, status: 'ready', payload: {},
    answers: { q1: 'A', q2: 'stored answer' }, durationMs: 99
  })) }
}

test('a failed second passage stops polling while the third waits', async () => {
  const initial = onlineSuiteFixture()
  initial.slots[1] = { part: 'P2', status: 'loading' }
  initial.slots.push({ part: 'P3', status: 'waiting' })
  let next = initial
  const page = mountOnlineSuite(initial, {
    get: async () => next,
    progress: async () => ({ readyCount: 1, loading: false })
  })
  await Promise.resolve()
  next = structuredClone(initial)
  next.slots[1] = { part: 'P2', status: 'failed', error: 'timeout' }
  await page.poll()
  assert.equal(page.suite.value.slots[1].status, 'failed')
  assert.equal(page.timers.size, 0)
})

test('a slow last-passage retry polls only progress until it can display the new snapshot', async () => {
  const failed = onlineSuiteFixture()
  failed.slots.push({ part: 'P3', status: 'failed', error: 'timeout' })
  const loading = structuredClone(failed)
  loading.slots[2] = { part: 'P3', status: 'loading' }
  const ready = structuredClone(failed)
  ready.slots[2] = { part: 'P3', status: 'ready', payload: { title: 'Third passage' } }
  let gets = 0, running = true
  const page = mountOnlineSuite(failed, {
    get: async () => ++gets === 1 ? failed : ready,
    retry: async () => loading,
    progress: async () => ({ readyCount: running ? 2 : 3, loading: running })
  })
  await Promise.resolve()
  assert.equal(page.timers.size, 0)
  await page.retry()
  await page.poll()
  assert.equal(gets, 1)
  assert.equal(page.suite.value.slots[2].status, 'loading')
  running = false
  await page.poll()
  assert.equal(gets, 2)
  assert.equal(page.suite.value.slots[2].payload.title, 'Third passage')
  assert.equal(page.timers.size, 0)
})

test('an interrupted suite resumes once and leaving cancels an in-flight progress response', async () => {
  const initial = onlineSuiteFixture()
  initial.slots[1] = { part: 'P2', status: 'interrupted' }
  let retries = 0, release
  const page = mountOnlineSuite(initial, {
    retry: async () => {
      retries++
      return { ...initial, slots: [initial.slots[0], { part: 'P2', status: 'loading' }] }
    },
    progress: () => new Promise(resolve => { release = resolve })
  })
  await Promise.resolve()
  await Promise.resolve()
  assert.equal(retries, 1)
  const pending = page.poll()
  page.unmount()
  release({ readyCount: 1, loading: true })
  await pending
  assert.equal(page.timers.size, 0)
})

test('online suite switches and closes keeping typed fill-ins and without replacing stored answers', async () => {
  const suite = onlineSuiteFixture()
  const writes = []
  const api = {
    async save(id, part, answers, durationMs) {
      writes.push({ id, part, answers, durationMs })
      const slot = suite.slots.find(slot => slot.part === part)
      if (answers != null) slot.answers = answers
      slot.durationMs = durationMs
    }
  }
  const page = mountOnlineSuite(suite, api)
  await Promise.resolve()
  assert.deepEqual(page.answersForSelected(), { q1: 'A', q2: 'stored answer' })
  page.elapse(200)
  await page.selectPart('P2')
  page.elapse(300)
  await page.selectPart('P1')
  assert.deepEqual(page.answersForSelected(), { q1: 'A', q2: 'stored answer' })
  page.elapse(50)
  assert.equal(await page.guard(), true)
  assert.deepEqual(writes, [
    { id: 'suite', part: 'P1', answers: null, durationMs: 299 },
    { id: 'suite', part: 'P2', answers: null, durationMs: 399 },
    { id: 'suite', part: 'P1', answers: null, durationMs: 349 }
  ])
  assert.ok(suite.slots.every(slot => slot.answers.q2 === 'stored answer'))
  const reopened = mountOnlineSuite(suite, api)
  await Promise.resolve()
  assert.deepEqual(reopened.answersForSelected(), { q1: 'A', q2: 'stored answer' })
})

test('online suite close waits for edits arriving while a timing checkpoint saves', async () => {
  const writes = []
  let release
  const page = mountOnlineSuite(onlineSuiteFixture(), {
    async save(_id, _part, answers) {
      writes.push(answers)
      if (writes.length === 1) await new Promise(resolve => { release = resolve })
    }
  })
  await Promise.resolve()
  const close = page.guard()
  await Promise.resolve()
  page.edit('P1', { q1: 'A', q2: 'new edit' })
  release()
  assert.equal(await close, true)
  assert.deepEqual(writes, [null, { q1: 'A', q2: 'new edit' }])
  await page.selectPart('P2')
  await page.selectPart('P1')
  assert.deepEqual(page.answersForSelected(), { q1: 'A', q2: 'new edit' })
})

test('online suite full submission keeps every stored answer even after timing checkpoints', async () => {
  const suite = onlineSuiteFixture()
  const snapshots = []
  const page = mountOnlineSuite(suite, {
    async save(_id, part, answers, time) {
      const index = suite.slots.findIndex(slot => slot.part === part)
      if (answers != null) suite.slots[index].answers = answers
      suite.slots[index].durationMs = time
    },
    async submit(_id, part, answers) {
      snapshots.push({ part, answers, stored: suite.slots.map(slot => slot.answers) })
      return { ...suite, status: 'completed', slots: suite.slots.map(slot => ({ ...slot, status: 'completed' })) }
    }
  })
  await Promise.resolve()
  await page.selectPart('P2')
  await page.submit(null)
  assert.deepEqual(snapshots, [{ part: null, answers: null, stored: [{ q1: 'A', q2: 'stored answer' }, { q1: 'A', q2: 'stored answer' }] }])
})

test('online suite single submission sends the full saved answers and restart allows its own route update', async () => {
  const suite = onlineSuiteFixture()
  const submissions = []
  const routed = []
  const next = { params: { suiteId: 'new-suite' } }
  const from = { params: { suiteId: 'suite' } }
  const page = mountOnlineSuite(suite, {
    save: async () => {},
    async submit(...args) {
      submissions.push(args)
      return { ...suite, status: 'completed', slots: suite.slots.map(slot => ({ ...slot, status: 'completed' })) }
    },
    restart: async () => ({ id: 'new-suite' })
  }, { async push(route) {
    assert.equal(page.routeChanged(next, from), true)
    assert.equal(await page.guard(next), true)
    assert.equal(await page.guard(), false)
    routed.push(route)
  } })
  await Promise.resolve()
  await page.submit('P1')
  assert.deepEqual(submissions, [['suite', 'P1', { q1: 'A', q2: 'stored answer' }, 99]])
  await page.restart()
  assert.deepEqual(routed, [{ name: 'OnlineReadingSuite', params: next.params }])
})

for (const mode of ['simulation', 'stationary']) {
  test(`${mode}: a committed submission with a lost response recovers before another draft write`, async () => {
    let committed = false, writes = 0, submits = 0, resumes = 0
    const routes = [], noop = () => {}
    const session = () => ({ sessionId:'suite', workflow:{version:2}, flowMode:mode,
      status: committed && mode==='simulation' ? 'completed' : 'active',
      sequence:[{assetId:'p1',status:committed?'submitted':'active',attemptId:committed?'attempt':null}] })
    const submit = async () => { submits++; committed=true; throw new Error('IPC response lost') }
    const deps = {
      vue,
      '@/api/tauri-bridge.js':{isTauriRuntime:()=>true},
      '@/api/suite-workflow.js':{suiteWorkflow:{submit}},
      '@/api/modes-repository.js':{getSuite:async()=>({session:session()}),submitSuitePassage:submit},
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
    await module.exports.useReadingModeFlow(options).submitAnswers()
    assert.equal(writes,1);assert.equal(submits,1);assert.equal(resumes,0)
    assert.equal(options.submitError.value,'')
    assert.equal(routes[0].name,mode==='simulation'?'PracticeReadingSuiteReview':'PracticeReadingReview')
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
    '@/api/suite-workflow.js': {},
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
    '@/api/suite-workflow.js': { suiteWorkflow: { submit: async () => { submits++; return suite } } },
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
  const flow = module.exports.useReadingModeFlow(options)
  await flow.submitAnswers()
  assert.match(options.submitError.value, /整套作答已保存/)
  await flow.submitAnswers()
  await flow.openCompletedSuiteReview()
  assert.equal(options.submitError.value, '')
  assert.equal(submits, 1)
  assert.equal(redirects, 2)
})
