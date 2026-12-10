import { t } from '../../../apps/writing-vue/src/i18n/index.js'
import assert from 'node:assert/strict'
import { test } from 'node:test'
import { readFileSync } from 'node:fs'
import { createRequire } from 'node:module'
const require = createRequire(new URL('../../../apps/writing-vue/package.json', import.meta.url))
const vue = require('vue'), ts = require('typescript')
const source = readFileSync(new URL('../../../apps/writing-vue/src/modules/practice-reading/useReadingModeFlow.ts', import.meta.url), 'utf8')
const compiled = ts.transpileModule(source, { compilerOptions:{module:ts.ModuleKind.CommonJS,target:ts.ScriptTarget.ES2022} }).outputText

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
