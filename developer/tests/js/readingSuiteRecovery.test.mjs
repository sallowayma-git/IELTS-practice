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

function mountOnlineSuite(suite, api, { query = {}, push = async () => {} } = {}) {
  let guard, routeChanged, mounted
  let clock = 0
  const open = new Function('deps', `
    const { computed, ref, api, mount, leave, performance } = deps
    const defineProps = () => ({ suiteId: 'suite' })
    const useRouter = () => deps.router
    const useRoute = () => deps.route
    const onMounted = mount
    const useDraftLeaveGuard = leave
    const t = key => key
    const onBeforeUnmount = () => {}
    const setTimeout = () => 1
    const clearTimeout = () => {}
    ${onlineSuitePage}
    return { answersForSelected: () => answersFor(selected.value), edit, selectPart, submit, restart, flush, error }
  `)({
    ...vue, api: { get: async () => suite, ...api }, router: { push }, route: { query },
    mount: callback => { mounted = callback },
    leave: (callback, changed) => { guard = callback; routeChanged = changed },
    performance: { now: () => clock }
  })
  mounted()
  return { ...open, guard, routeChanged, elapse: value => { clock += value } }
}

function onlineSuiteFixture() {
  return { status: 'active', slots: ['P1', 'P2'].map(part => ({
    part, status: 'ready', payload: {},
    answers: { q1: 'A', q2: 'stored answer' }, durationMs: 99
  })) }
}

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
