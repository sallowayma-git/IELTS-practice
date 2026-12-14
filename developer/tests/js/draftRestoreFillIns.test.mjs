// Typed (fill-in) answers must come back from a saved draft, and the autosave
// that follows the restore must send them again: the draft save REPLACES the
// stored answer set, so a blank restored here would erase the learner's text.
import assert from 'node:assert/strict'
import { test } from 'node:test'
import { readFileSync } from 'node:fs'
import { createRequire } from 'node:module'

const appRequire = createRequire(new URL('../../../apps/writing-vue/package.json', import.meta.url))
const ts = appRequire('typescript')
const src = (path) => readFileSync(new URL(`../../../apps/writing-vue/src/${path}`, import.meta.url), 'utf8')
const SOURCE_OVERRIDE = process.env.DRAFT_RESTORE_SOURCE_ROOT // proof harness only: points at a pristine checkout
const read = (path) => SOURCE_OVERRIDE ? readFileSync(`${SOURCE_OVERRIDE}/${path}`, 'utf8') : src(path)

function slice(source, startMarker, endMarker) {
  const start = source.indexOf(startMarker)
  const end = source.indexOf(endMarker, start)
  assert.ok(start >= 0 && end > start, `cannot slice ${startMarker}`)
  return source.slice(start, end)
}

function realAnswerStore(payload) {
  const module = { exports: {} }
  const compiled = ts.transpileModule(src('modules/practice-reading/useReadingAnswers.ts'),
    { compilerOptions: { module: ts.ModuleKind.CommonJS, target: ts.ScriptTarget.ES2022 } }).outputText
  new Function('require', 'module', 'exports', compiled)(appRequire, module, module.exports)
  const store = module.exports.useReadingAnswers({ payloadSource: () => payload })
  store.initializeAnswers(payload)
  return store
}

const payload = { questionOrder: ['q1', 'q6', 'q7'] }
const savedRows = [
  { questionId: 'q1', answer: 'FALSE' },
  { questionId: 'q6', answer: 'wheat' },
  { question_id: 'q7', answer: 'cooking' }
]

async function restoreReading(scope = {}) {
  const store = realAnswerStore(payload)
  const hydrated = []
  const body = slice(read('views/PracticeReadingPage.vue'), 'async function hydrateOpenDraft(', '\nfunction fillCorrectAnswersFromPayload')
  const hydrate = new Function('deps', `
    const { payload, store, getOpenReadingDraft, readingDraftOwnerMatches, hydrateFromDraftAnswers, t } = deps
    const materialMode = { value: false }
    const assignAnswer = store.assignAnswer
    const showSnapshotMessage = () => {}
    const savedSuitePassages = new Set()
    // stand-in for the removed helper: a regression shows up as blank answers, not a ReferenceError
    const clearDraftFillIns = (_payload, rows) => rows.map(row => ({ ...row, answer: '' }))
    let tauriAttemptId = ''
    ${body}
    return hydrateOpenDraft
  `)({
    payload: { value: payload }, store, t: key => key,
    getOpenReadingDraft: async () => ({ attempt: { id: 'attempt-1', answers: savedRows, ...(scope.attempt || {}) }, timer: null }),
    readingDraftOwnerMatches: () => true,
    hydrateFromDraftAnswers: rows => hydrated.push(rows)
  })
  await hydrate('asset-1', scope.suiteId || null, scope.endlessSessionId || null)
  return { store, hydrated }
}

for (const [label, scope] of [
  ['single passage', {}],
  ['suite passage', { suiteId: 'suite-1' }],
  ['endless passage', { endlessSessionId: 'endless-1' }]
]) {
  test(`reading draft restore keeps typed answers (${label})`, async () => {
    const { store, hydrated } = await restoreReading(scope)
    assert.equal(store.getAnswerValue('q7'), 'cooking')
    assert.equal(store.getAnswerValue('q6'), 'wheat')
    assert.equal(store.getAnswerValue('q1'), 'FALSE')
    assert.deepEqual(hydrated[0].map(row => row.answer), ['FALSE', 'wheat', 'cooking'], 'timeline hydration saw blanked rows')
  })

  test(`the autosave right after a reading restore sends the saved answers back (${label})`, async () => {
    const { store } = await restoreReading(scope)
    // writeTauriDraft sends snapshotAnswers(); the repository replaces the stored set with it.
    assert.deepEqual(store.snapshotAnswers(), { q1: 'FALSE', q6: 'wheat', q7: 'cooking' })
  })
}

test('listening draft restore keeps typed answers', () => {
  const store = realAnswerStore({ questionOrder: ['q1', 'q2'] })
  const body = slice(read('views/ListeningExamPage.vue'), 'async function restoreDraft(', '\nasync function loadReview(')
  const restore = new Function('deps', `
    const { store, t } = deps
    const { assignAnswer } = store
    const listeningAttempt = { fetchOpenDraft: async () => null }
    const props = { assetId: 'l1' }
    const attemptId = { value: '' }, draftRestored = { value: false }, activeSection = { value: 1 }
    const activeQuestionId = { value: null }, pendingAudioPosition = { value: null }
    const draftClock = { restore() {} }
    const payload = { value: { questionGroups: [] } }
    const timeline = { hydrateFromDraftAnswers() {} }
    let hydrating = false, audioCheckpoint = 0
    const isDraftForAsset = () => true
    const clearDraftFillIns = (_payload, rows) => rows.map(row => ({ ...row, answer: '' }))
    const readListeningDraftPosition = () => null
    ${body}
    return restoreDraft
  `)({ store, t: key => key })
  return restore({ id: 'attempt-9', durationMs: 1, answers: [{ questionId: 'q1', answer: 'A' }, { questionId: 'q2', answer: 'museum' }] })
    .then(() => assert.deepEqual(store.snapshotAnswers(), { q1: 'A', q2: 'museum' }))
})

test('no reading or listening page blanks typed answers when it restores a draft', () => {
  for (const file of ['views/PracticeReadingPage.vue', 'views/ListeningExamPage.vue', 'views/OnlineReadingSuitePage.vue', 'App.vue', 'modules/practice-reading/useReadingModeFlow.ts', 'modules/reading-unified/composables/useNativeAnswerControls.js']) {
    assert.doesNotMatch(src(file), /clearDraftFillIns|getFillInQuestionIds|clearUnvisitedSuiteFillIns|savedSuitePassages|beforeSubmitSimulation/, file)
  }
})
