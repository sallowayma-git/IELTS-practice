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
    new Function('require','module','exports',compiled)(name=>deps[name],module,module.exports)
    const options={router:{push:async ()=>assert.fail('suite recovery must replace the submitted route'),replace:async r=>routes.push(r)},assetSource:vue.ref({id:'p1'}),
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
