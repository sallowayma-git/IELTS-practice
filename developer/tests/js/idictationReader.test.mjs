import { t } from '../../../apps/writing-vue/src/i18n/index.js'
import assert from 'node:assert/strict'
import { test } from 'node:test'
import { readFileSync } from 'node:fs'
import { createRequire } from 'node:module'

const appRequire = createRequire(new URL('../../../apps/writing-vue/package.json', import.meta.url))
const ts = appRequire('typescript')
const vue = appRequire('vue')
const read = path => readFileSync(new URL(`../../../${path}`, import.meta.url), 'utf8')

function moduleFrom(path, replacements) {
  const compiled = ts.transpileModule(read(path), {
    compilerOptions:{module:ts.ModuleKind.CommonJS,target:ts.ScriptTarget.ES2022}
  }).outputText
  const module = {exports:{}}
  new Function('require','module','exports',compiled)(name => name.endsWith('/i18n/index.js') ? { t } : replacements[name] || appRequire(name), module, module.exports)
  return module.exports
}

function examLibrary(remote) {
  return moduleFrom('plug/idictation/readingLibrary.js', {
    vue,
    '@/api/idictation.js': {
      idictation: remote,
      isIdictationReading: id => String(id).startsWith('idictation-reading-')
    }
  })
}

test('the shelf and catalog open through the provider, and a stale or offline session cannot enable practice', async () => {
  const id = 'idictation-reading-asset'
  const calls = []
  const remote = {
    openReading: async (...args) => { calls.push(args); return id },
    readingState: async () => ({ phase: 'ready', sessionReady: true })
  }
  const lib = examLibrary(remote)
  const fromCatalog = await lib.openReading({ testId: '2101' })
  const fromShelf = await lib.openReading({ id })
  assert.deepEqual(fromShelf, fromCatalog)
  assert.deepEqual(calls, [['2101', null], [null, id]])
  assert.equal((await lib.prepareReadingPractice(id)).phase, 'ready')
  assert.equal(calls.length, 2, 'navigation reuses its newly established session')
  assert.equal((await lib.prepareReadingPractice(id)).phase, 'ready')
  assert.equal(calls.length, 3, 'a reload must bind again')
  remote.readingState = async () => ({ phase: 'ready', sessionReady: false })
  await assert.rejects(lib.prepareReadingPractice(id))
  remote.openReading = async () => 'idictation-reading-another-account'
  await assert.rejects(lib.openReading({ id }))
  remote.openReading = async () => { throw new Error('offline') }
  await assert.rejects(lib.prepareReadingPractice(id), /offline/)
  remote.openReading = async () => { lib.resetReadingLibrary(); return id }
  await assert.rejects(lib.openReading({ id }))
})

test('a frozen reading can open without a connection, and rechecking requires the original session', async () => {
  const assetId = 'idictation-reading-asset'
  const attemptId = 'existing-attempt'
  const input = { assetId, attemptId }
  const calls = []
  let state = { phase: 'prepared', attemptId }
  const remote = {
    readingState: async () => state,
    openReading: async (testId, asset) => { calls.push([testId, asset]); return asset }
  }
  const lib = examLibrary(remote)
  const prepared = await lib.prepareReadingPractice(assetId)
  assert.equal(lib.readingFrozen(prepared), true)
  assert.equal(calls.length, 0)
  const fail = async () => { throw new Error('lost response') }
  let observed
  state = { phase: 'unknown', attemptId }
  await assert.rejects(lib.submitReadingPractice(input, prepared, fail, value => { observed = value }), /lost response/)
  assert.equal(lib.readingFrozen(observed), true)
  assert.deepEqual(calls, [[null, assetId]])
  state = { phase: 'completed', attemptId, recoveredDraftId: 'later-edit' }
  const recovered = await lib.submitReadingPractice(input, observed, fail, () => assert.fail('already committed'))
  assert.deepEqual(recovered.submission, { ...input, recoveredDraftId: 'later-edit' })
  state = { phase: 'rejected', attemptId }
  await assert.rejects(lib.submitReadingPractice(input, prepared, fail, value => { observed = value }))
  assert.equal(lib.readingFrozen(observed), false)
})

test('a pending reading exits without an autosave but protects edits while submission is in flight', async () => {
  const source = read('apps/writing-vue/src/views/PracticeReadingPage.vue')
  const start = source.indexOf('useDraftLeaveGuard(async (to) =>')
  const end = source.indexOf('let snapshotMessageTimer', start)
  const state = {
    isSavedSuiteSwitch: () => false, suiteSwitchAssetId: vue.ref(''),
    endingSuite: vue.ref(false), suiteOutdated: vue.ref(false), timerRunning: vue.ref(false), stopPracticeTimer() {}, isEndlessMode: vue.ref(false),
    activeSuiteSessionId: vue.ref(''), commitPendingText() {},
    flushReadingEdits: async () => true, idictationSending: vue.ref(false),
    idictation: { readingState: async () => ({ phase: 'ready' }) },
    readingFrozen: examLibrary({}).readingFrozen,
    props: {}, suiteSession: vue.ref(null), isTauriRuntime: () => true,
    examReady: vue.ref(true), asset: vue.ref({ id: 'idictation-reading-asset' }),
    readOnlyMode: vue.ref(true), idictationPreview: vue.ref(false), submitting: vue.ref(false), tauriAttemptId: 'saved',
    draftQueue: { save: () => assert.fail('a pending submission must not autosave') }
  }
  const canWrite = source.slice(source.indexOf('function canWriteDraft()'), source.indexOf('async function writeTauriDraft()'))
  const leave = new Function('state', `with (state) {
    let guard
    function useDraftLeaveGuard(fn) { guard = fn }
    ${canWrite}
    ${source.slice(start, end)}
    return guard
  }`)(state)
  assert.notEqual(await leave(), false)
  // A preview paper saves its local draft on the way out like any other paper.
  let previewSaves = 0
  const refuseSave = state.draftQueue
  state.draftQueue = { save: async () => { previewSaves += 1; return true }, flush: async () => true }
  state.readOnlyMode.value = false
  state.idictationPreview.value = true
  assert.notEqual(await leave(), false)
  assert.equal(previewSaves, 1)
  state.draftQueue = refuseSave
  state.idictationPreview.value = false
  state.readOnlyMode.value = true
  state.idictationSending.value = true
  assert.equal(await leave(), false)
  state.idictation.readingState = async () => ({ phase: 'unknown', attemptId: 'other' })
  assert.equal(await leave(), false)
  state.idictation.readingState = async () => ({ phase: 'unknown', attemptId: 'saved' })
  assert.equal(await leave(), true)
  assert.equal(await leave({ params: {} }), false)
})

test('Reader catalog ignores responses arriving after disconnect and keeps pagination', async () => {
  let resolve
  const remote = {readerCatalog: () => new Promise(done => {resolve = done})}
  const lib = moduleFrom('plug/idictation/readerLibrary.js', {'vue':vue,'@/api/idictation.js':{idictation:remote}})
  const pending = lib.loadReaderCatalog()
  lib.resetReaderLibrary()
  resolve({items:[{id:'2'}],total:1,page:1,pageSize:24})
  await pending
  assert.equal(lib.readerRows.value.length, 0)
  assert.equal(lib.readerBusy.value, false)
  const next = lib.loadReaderCatalog(2)
  resolve({items:[{id:'20',part:2,test:1,book:21,track:'a'}],total:25,page:2,pageSize:24})
  await next
  assert.equal(lib.readerPage.value, 2)
  assert.equal(lib.readerCards.value[0].practiceKind, 'material')
  assert.equal(lib.readerCards.value[0].category, 'P2')
})

test('disabled material timer does not call IPC or submit a late exam tick', async () => {
  const pending=[]
  let submissions=0
  const {useReadingTimer} = moduleFrom('apps/writing-vue/src/modules/practice-reading/useReadingTimer.ts', {
    'vue':vue,
    '@/api/tauri-bridge.js':{invokeData: () => new Promise(resolve=>pending.push(resolve))}
  })
  globalThis.window={setInterval:()=>1,clearInterval:()=>{}}
  const enabled=vue.ref(false)
  const timer=useReadingTimer({enabled,onAutoSubmit:()=>submissions++})
  timer.startPracticeTimer()
  timer.toggleTimer()
  timer.stopPracticeTimer()
  assert.equal(pending.length,0)
  enabled.value=true
  timer.startPracticeTimer()
  assert.equal(pending.length,1)
  enabled.value=false
  pending[0]({ elapsedSeconds: 100, shouldAutoSubmit: true })
  await new Promise(resolve=>setImmediate(resolve))
  assert.equal(timer.timerRunning.value,false)
  assert.equal(timer.elapsedSeconds.value,0)
  assert.equal(submissions,0)
})

test('material reading takes the early branch before exam initialization', async () => {
  const source=read('apps/writing-vue/src/views/PracticeReadingPage.vue')
  const start=source.indexOf('async function loadAsset()')
  const end=source.indexOf('\nwatch(',start)
  const fn=source.slice(start,end)
  const ref=value=>({value})
  let initialized=0
  const position = {blockKey:'p1',textOffset:8}
  const restored = []
  const unexpected=()=>{throw new Error('material reached exam side effect')}
  const noop=()=>{}
  const context={t,suiteOutdated:ref(false),practiceSuite:{awaitingStatus:ref(false)},suiteSubmitFailed:ref(false),assetLoadGeneration:0,pageAlive:ref(true),examReady:ref(true),draftQueue:{reset:noop},tauriAttemptId:'old',
    idictationExam:ref(false), idictationState:ref(null), idictationPending:ref(false),
    unavailableVersion:ref(false),previousVersionRecord:ref(null),isTauriRuntime:()=>true,
    props:{assetId:'idictation-material-test'},route:{params:{},query:{}},error:ref(''),submitError:ref(''),submission:ref(null),
    materialError:ref(''),reviewLoadError:ref(''),reviewLoading:ref(false),localRecord:ref(null),localRecordLoading:ref(false),isJiufenAsset:()=>false,locatedSentences:ref([]),suiteSession:ref(null),endlessNextAssetId:ref(''),materialMode:ref(true),vocabularySourceMode:ref(false),
    readerProgressError:ref(''),readerProgressMessage:ref(''),readerState:ref({position}),
    nextTick:async()=>{},readingPassagePane:ref({restoreReadingPosition:value=>restored.push(value)}),
    flushReadingEdits:async()=>true,detachHighlightDocumentListeners:noop,clearReadingAssetError:noop,
    clearSnapshotMessage:noop,resetAttemptReviewState:noop,resetAttemptMetadata:noop,resetReadingCoachState:noop,
    closeFloatingPanels:noop,resetHighlightUiStateFromComposable:noop,clearReadingNotesDraft:noop,clearEndlessTimer:noop,
    resetPracticeTimerClock:noop,loadReadingAsset:async()=>({payload:{practiceKind:'material'}}),
    initializeReadingAnswers:()=>initialized++,attachHighlightDocumentListeners:unexpected,loadReadingNotes:unexpected,
    ensureMemorizeSession:unexpected,hydrateOpenDraft:unexpected,startPracticeTimer:unexpected,
    isEndlessMode:ref(true),activeSuiteSessionId:ref('old-suite'),isMemorizeMode:ref(true),reconcileEndlessRoute:unexpected
  }
  // Execute the actual page function, with all exam side-effect entrances armed.
  const run=new Function('context',`with(context){${fn}; return loadAsset();}`)
  await run(context)
  assert.equal(initialized,1)
  assert.deepEqual(restored,[position])
  assert.equal(context.tauriAttemptId,'')
  assert.equal(context.examReady.value,false)
})

test('late memorize and endless responses cannot navigate over a new Reader', async () => {
  let resolve, active=true
  const navigation=[]
  const {useReadingModeFlow}=moduleFrom('apps/writing-vue/src/modules/practice-reading/useReadingModeFlow.ts', {
    'vue':vue,'@/api/tauri-bridge.js':{isTauriRuntime:()=>true},
    '@/api/commands.js': { suiteWorkflow: {} },
    '../practice-library/suiteLock.js': {},
    '@/api/modes-repository.js':{createMemorize:()=>new Promise(done=>resolve=done),getEndless:()=>new Promise(done=>resolve=done)},
    './readingModeFlowCore.js':{buildEndlessNextRoute:id=>({params:{assetId:id}})}
  })
  const asset=vue.ref({id:'old-exam'}), memorized=vue.ref('')
  const flow=useReadingModeFlow({assetSource:asset,activeMemorizeAttemptId:memorized,
    isMemorizeMode:()=>active,isEndlessMode:()=>active,activeSuiteSessionId:'',activeEndlessSessionId:'old-endless',
    router:{replace:target=>navigation.push(target)}})
  const pending=flow.ensureMemorizeSession(()=>active)
  active=false;asset.value={id:'idictation-material-new'}
  resolve({session:{attempt:{id:'old-attempt'}}})
  await pending
  assert.equal(memorized.value,'')
  assert.deepEqual(navigation,[])
  active=true;asset.value={id:'old-exam'}
  const endless=flow.reconcileEndlessRoute(()=>active)
  active=false;asset.value={id:'idictation-material-new'}
  resolve({session:{currentAssetId:'another-exam'}})
  assert.equal(await endless,false)
  assert.deepEqual(navigation,[])
})
