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

function loadPracticeModule(name, imports = {}) {
  const module = { exports: {} }
  const compiled = ts.transpileModule(src('modules/practice-reading/' + name + '.ts'),
    { compilerOptions: { module: ts.ModuleKind.CommonJS, target: ts.ScriptTarget.ES2022 } }).outputText
  new Function('require', 'module', 'exports', compiled)(id => imports[id] || appRequire(id), module, module.exports)
  return module.exports
}

const answers = loadPracticeModule('useReadingAnswers')
const ids = loadPracticeModule('readingQuestionIds')
const { useQuestionTimeline } = loadPracticeModule('useQuestionTimeline', {
  './useReadingAnswers': answers, './readingQuestionIds': ids
})

function realAnswerStore(payload, options = {}) {
  const store = answers.useReadingAnswers({ payloadSource: () => payload, ...options })
  store.initializeAnswers(payload)
  return store
}

const payload = { questionOrder: ['q1', 'q6', 'q7'] }
const savedRows = [
  { questionId: 'q1', answer: 'FALSE' },
  { questionId: 'q6', answer: 'wheat' },
  { question_id: 'q7', answer: 'cooking' }
]

function practiceRound() {
  let elapsed = 0, interactions = 0
  const timeline = useQuestionTimeline({
    payloadSource: () => payload, getRawAnswer: id => store.getRawAnswer(id),
    elapsedClock: () => elapsed, trackRevisions: true, onInteraction: () => interactions++
  })
  const store = realAnswerStore(payload, { onTrack: timeline.recordAnswerTimeline })
  const source = src('modules/reading-unified/composables/useNativeAnswerControls.js')
    .replace(/import\s*\{[\s\S]*?\}\s*from\s*['"][^'"]+['"]/g, '').replace(/export /g, '')
  const create = new Function('normalizeQuestionId', source + '\nreturn useNativeAnswerControls')(ids.normalizeQuestionId)
  const controls = create({ ...store, readOnlySource: () => false })
  const target = { name: 'q6', type: 'text', tagName: 'INPUT', value: '' }
  return {
    store, timeline, interactions: () => interactions,
    row: () => timeline.buildPersistedQuestionTimeline().find(entry => entry.questionId === 'q6'),
    send(type, value = target.value, options = {}) {
      elapsed += 100
      target.value = value
      controls.handleQuestionInput({ type, target, ...options })
    }
  }
}

for (const input of ['typed', 'pasted', 'composed']) {
  test(input + ' waterproof is one first answer regardless of input, change and blur event count', () => {
    const p = practiceRound()
    if (input === 'typed') {
      for (let end = 1; end <= 10; end++) {
        p.send('input', 'waterproof'.slice(0, end))
        assert.equal(p.row().answeredAt, null, 'an autosave must not finish the answer')
      }
    } else if (input === 'composed') {
      p.send('compositionstart')
      p.send('input', 'water', { isComposing: true })
      p.send('keydown', 'water', { key: 'Enter', keyCode: 229 })
      assert.equal(p.store.getRawAnswer('q6'), '')
      p.send('compositionend', 'waterproof')
      p.send('input')
    } else {
      p.send('input', 'waterproof', { inputType: 'insertFromPaste' })
    }
    assert.equal(p.store.snapshotAnswers().q6, 'waterproof')
    assert.equal(p.row().editingFrom, '')
    p.send('change')
    p.send('focusout')
    p.timeline.commitPendingText()
    assert.equal(p.row().changeCountVersion, 2)
    assert.equal(p.row().changeCount, 0)
    assert.equal(p.row().editingFrom, undefined)
    assert.ok(p.row().answeredAt)
    assert.equal(p.interactions(), 1)
  })
}

test('only a distinct confirmed answer counts, including a final edit still focused on submit', () => {
  const p = practiceRound()
  p.send('input', 'cotton')
  p.timeline.recordQuestionVisit('q7')
  p.send('input', 'cot')
  p.send('input', 'cotton ')
  p.send('focusout')
  assert.equal(p.row().changeCount, 0)
  p.send('input', '')
  p.send('input', 'water')
  assert.equal(p.row().changeCount, 0)
  p.send('input', 'waterproof')
  p.send('keydown', undefined, { key: 'Enter' })
  p.send('change')
  assert.equal(p.row().changeCount, 1)
  assert.equal(p.timeline.buildRevisions().q6.answer, 'cotton')
  p.send('input', 'museum')
  p.timeline.commitPendingText()
  assert.equal(p.row().changeCount, 2)
  assert.equal(p.interactions(), 3)
  assert.ok(p.row().elapsedMs > 0, 'a visit can start at zero on the listening clock')
})

test('resuming an open edit keeps the committed baseline and raw unfinished text', () => {
  for (const [from, expectedChanges] of [['', 0], ['cotton', 1], ['waterproof', 0]]) {
    const p = practiceRound()
    if (from) p.send('change', from)
    p.send('input', 'water ')
    const draft = { ...p.row(), answer: p.store.getRawAnswer('q6') }
    const resumed = practiceRound()
    resumed.timeline.hydrateFromDraftAnswers([draft], {
      changeCountVersion: 2, editing: { q6: { from: draft.editingFrom } }
    })
    resumed.store.assignAnswer('q6', draft.answer)
    assert.equal(resumed.store.snapshotAnswers().q6, 'water ')
    resumed.send('input', 'waterproof')
    resumed.timeline.commitPendingText()
    assert.equal(resumed.row().changeCount, expectedChanges)
  }
})

test('independent edits merged from two devices settle only when each field is confirmed', () => {
  const p = practiceRound()
  const rows = [{ questionId: 'q6', answer: 'water' }, { questionId: 'q7', answer: 'ink' }]
  p.timeline.hydrateFromDraftAnswers(rows, {
    changeCountVersion: 2, editing: { q6: { from: '' }, q7: { from: 'pen' } }
  })
  for (const row of rows) p.store.assignAnswer(row.questionId, row.answer)
  p.send('input', 'waterproof')
  p.send('focusout')
  assert.equal(p.row().changeCount, 0)
  const other = () => p.timeline.buildPersistedQuestionTimeline().find(row => row.questionId === 'q7')
  assert.equal(other().editingFrom, 'pen')
  assert.equal(other().changeCount, 0)
  p.timeline.commitPendingText()
  p.timeline.commitPendingText()
  assert.equal(other().changeCount, 1)
  assert.equal(other().editingFrom, undefined)
})

test('legacy counts survive resume and option switches still count immediately', () => {
  const p = practiceRound()
  p.timeline.hydrateFromDraftAnswers([{ question_id: 'q6', answer: 'old', change_count: 7 }])
  p.store.assignAnswer('q6', 'old')
  p.send('input', 'new')
  p.send('change')
  assert.equal(p.row().changeCount, 8)
  assert.equal(p.row().changeCountVersion, undefined)
  p.timeline.reset()
  p.store.initializeAnswers()
  for (const letter of ['A', 'B', 'B', 'C']) {
    p.send('input', '', { target: { type: 'radio', name: 'q6', checked: true, value: letter } })
  }
  assert.equal(p.row().changeCountVersion, 2)
  assert.equal(p.row().changeCount, 2)
})

test('draft edits keep spaces while completion, comparisons and timeline use normalized answers', () => {
  const changes = []
  const store = realAnswerStore(payload, { onMutate: (_id, _value, change) => changes.push(change) })
  store.setAnswer('q6', '   ')
  assert.equal(store.hasAnswer('q6'), false)
  assert.equal(store.answeredCount.value, 0)
  store.setAnswer('q6', 'New')
  store.setAnswer('q6', 'New ')
  assert.equal(changes.at(-1).changed, true, 'a trailing space must schedule a new save')
  assert.equal(changes.at(-1).previousFingerprint, 'New')
  assert.equal(changes.at(-1).nextFingerprint, 'New')
  assert.equal(store.snapshotAnswers().q6, 'New ')
  assert.equal(Object.fromEntries(store.getAnswerEntries()).q6, 'New ')
  assert.equal(store.answeredCount.value, 1)
  const resumed = realAnswerStore(payload)
  resumed.assignAnswer('q6', store.snapshotAnswers().q6)
  assert.equal(resumed.getRawAnswer('q6'), 'New ')
  resumed.setAnswer('q6', resumed.getAnswerValue('q6') + 'York')
  assert.equal(resumed.snapshotAnswers().q6, 'New York')
  resumed.setAnswer('q7', [' A ', '', 'B'])
  assert.deepEqual(resumed.getRawAnswer('q7'), ['A', 'B'])
})

test('native sync leaves an active or composing input alone, then restores a changed value once', () => {
  const source = src('modules/reading-unified/composables/useNativeAnswerControls.js')
    .replace(/import\s*\{[\s\S]*?\}\s*from\s*['"][^'"]+['"]/g, '').replace(/export /g, '')
  const store = realAnswerStore(payload)
  let value = 'New ', writes = 0
  const input = {
    type: 'text', name: 'q6', setAttribute() {},
    get value() { return value }, set value(next) { writes += 1; value = next }
  }
  const document = {
    activeElement: input,
    querySelectorAll: selector => selector.startsWith(':is(') && selector.endsWith('[name="q6"]') ? [input] : []
  }
  const create = new Function('document', 'normalizeQuestionId', 'escapeCss', 'resolveAnswerAliases',
    source + '\nreturn useNativeAnswerControls')(document, id => id, id => id, id => [id])
  const controls = create({
    ...store, payloadSource: () => payload, readOnlySource: () => false,
    getInteraction: () => null, isDragDropControl: () => false
  })
  controls.handleQuestionInput({ type: 'input', target: input })
  assert.equal(store.getRawAnswer('q6'), 'New ')
  controls.syncNativeControl('q6', 'stale')
  assert.equal(writes, 0)
  controls.handleQuestionInput({ type: 'compositionstart', target: input })
  document.activeElement = null
  value = 'New Y'
  controls.handleQuestionInput({ type: 'input', target: input, isComposing: true })
  controls.syncDomAnswers()
  assert.equal(writes, 0)
  assert.equal(store.getRawAnswer('q6'), 'New ')
  value = 'New York'
  controls.handleQuestionInput({ type: 'compositionend', target: input })
  assert.equal(store.getRawAnswer('q6'), 'New York')
  controls.syncDomAnswers()
  assert.equal(writes, 0)
  store.assignAnswer('q6', 'Restored ')
  controls.syncDomAnswers()
  assert.equal(value, 'Restored ')
  assert.equal(writes, 1)
})

test('reading never drives native controls from page updates or serializes answers in a watcher', () => {
  const page = src('views/PracticeReadingPage.vue')
  assert.doesNotMatch(page, /\bonUpdated\b|JSON\.stringify\(snapshotAnswerMap\(\)\)/)
  for (const path of ['practice-reading/components/ReadingQuestionPane.vue', 'practice-listening/components/ListeningQuestionPane.vue']) {
    const pane = src('modules/' + path)
    assert.match(pane, /@compositionstart="\$emit\('question-input', \$event\)"/)
    assert.match(pane, /@compositionend="\$emit\('question-input', \$event\)"/)
  }
})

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
    const draftQueue = { markStored() {} }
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
  for (const file of ['views/PracticeReadingPage.vue', 'views/ListeningExamPage.vue', 'App.vue', 'modules/practice-reading/useReadingModeFlow.ts', 'modules/reading-unified/composables/useNativeAnswerControls.js']) {
    assert.doesNotMatch(src(file), /clearDraftFillIns|getFillInQuestionIds|clearUnvisitedSuiteFillIns|savedSuitePassages|beforeSubmitSimulation/, file)
  }
})
