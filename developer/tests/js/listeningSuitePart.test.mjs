import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { createRequire } from 'node:module'
import { test } from 'node:test'
import { canOpenSuitePart, isSuitePartSent, isSuiteSubmissionCommitted, suiteProgress } from '../../../apps/writing-vue/src/modules/practice-library/suiteLock.js'
import { usePracticeSuite } from '../../../apps/writing-vue/src/modules/practice-library/usePracticeSuite.js'
import { suiteWorkflow } from '../../../apps/writing-vue/src/api/commands.js'
import { historyReturnPath, installHistoryReturn } from '../../../apps/writing-vue/src/modules/history/return.js'
import { readListeningDraftPosition } from '../../../apps/writing-vue/src/modules/practice-listening/listeningDraftState.js'

const require = createRequire(new URL('../../../apps/writing-vue/package.json', import.meta.url))
const { computed, ref } = require('vue')
const read = path => readFileSync(new URL(`../../../apps/writing-vue/src/${path}`, import.meta.url), 'utf8').replace(/\r\n/g, '\n')
const page = read('views/ListeningExamPage.vue')
const fn = name => page.match(new RegExp(`^(async )?function ${name}\\([\\s\\S]*?^\\}`, 'm'))[0]

function composable({ flowMode = 'simulation', statuses = ['active', 'pending', 'pending', 'pending'], source = 'jiufen-native-', reply = {} } = {}) {
  const calls = []
  const session = {
    sessionId: 's', updatedAt: 'version-1', activity: 'listening', status: 'active', flowMode, currentIndex: 0,
    sequence: statuses.map((status, i) => ({ assetId: `${source}${i + 1}`, attemptId: `listening-s-p${i + 1}`, status })),
    workflow: { passages: statuses.map((_, i) => ({ questionCount: 10, answeredCount: i, displayMap: { q1: String(i * 10 + 1) }, position: null })) }
  }
  const body = read('modules/practice-listening/useListeningSuite.js').replace(/^import .*$/gm, '').replace('export function', 'function')
  const deps = {
    computed, ref, t: key => key,
    useReadingTimer: () => ({ getPracticeTimerSnapshot: () => ({}) }),
    suiteWorkflow: {
      submitAnswers: suiteWorkflow.submitAnswers,
      get: () => deps.readSession(),
      submit: async args => { calls.push(['submit', args]); return { suite: session, ...reply } },
      progress: async cmd => { calls.push(['progress', cmd]); return session }
    },
    usePracticeSuite: options => usePracticeSuite(options, deps.suiteWorkflow),
    readSession: async () => session,
    saveSuitePassageDraft: async () => ({}),
    canOpenSuitePart, isSuitePartSent, isSuiteSubmissionCommitted, suiteProgress, announceRecoveredDraft: () => {}, endSuite: async () => null, cancelSuite: async () => ({})
  }
  const use = new Function(...Object.keys(deps), `${body}; return useListeningSuite`)(...Object.values(deps))
  const suite = use({ suiteId: 's', assetId: () => `${source}1`, reviewMode: () => false, ready: () => true })
  return { suite, calls, session, deps }
}

test('a stale draft cannot be written again or followed by a switch or submit', async () => {
  const h = composable()
  await h.suite.load()
  let writes = 0
  h.deps.suiteWorkflow.save = async ({ expectedUpdatedAt }) => {
    assert.equal(expectedUpdatedAt, 'version-1')
    writes++
    throw Object.assign(new Error('stale'), { kind: 'conflict' })
  }
  await assert.rejects(h.suite.save({}))
  assert.equal(h.suite.outdated.value, true)
  assert.equal(h.suite.canOpen(1), false)
  await assert.rejects(h.suite.save({}))
  await assert.rejects(h.suite.grade())
  assert.equal(writes, 1)
  assert.deepEqual(h.calls, [])
})

test('a lost draft reply stops edits before more answers can accumulate', async () => {
  const h = composable()
  await h.suite.load()
  h.deps.suiteWorkflow.save = async () => {
    throw Object.assign(new Error('lost reply'), { kind: 'outcome_unknown' })
  }
  await assert.rejects(h.suite.save({}))
  assert.equal(h.suite.outdated.value, true)
  assert.equal(h.suite.canOpen(1), false)
})

test('a close after a lost submit reply cannot adopt another client’s answers', async () => {
  const h = composable()
  await h.suite.load()
  h.suite.awaitingStatus.value = true
  h.deps.readSession = async () => ({ ...h.session, updatedAt: 'version-2' })
  await assert.rejects(h.suite.end(() => assert.fail('stale close')))
  assert.equal(h.suite.outdated.value, true)
  await assert.rejects(h.suite.save({}))
})

test('local and online parts use the same saved version and command', async () => {
  for (const source of ['jiufen-native-', 'local-']) {
    for (const flowMode of ['classic', 'simulation']) {
      const h = composable({ flowMode, source })
      await h.suite.load()
      assert.equal(await h.suite.grade(), null)
      assert.deepEqual(h.calls, [['submit', { suiteId: 's', assetId: flowMode === 'classic' ? source + '1' : null,
        expectedUpdatedAt: 'version-1', revisions: undefined }]])
    }
  }
})

test('answers held by the source lock a listening simulation as a whole', async () => {
  const failed = { assetId: 'jiufen-native-2', category: 'P2', message: 'offline' }
  const unsent = composable({ reply: { failed } })
  await unsent.suite.load()
  assert.equal(unsent.suite.sentLocked.value, false, 'a send that never left stays editable')
  const h = composable({ reply: { failed } })
  h.session.sentAssetIds = ['jiufen-native-2']
  await h.suite.load()
  assert.deepEqual(await h.suite.grade({}), failed)
  assert.equal(h.suite.sentLocked.value, true, 'another part of the set is locked with it')
  assert.equal(h.suite.canOpen(2), true, 'parts can still be looked through')
  assert.equal(h.suite.redirect(), null)
})

test('parts follow the reading suite rules for moving and leaving', async () => {
  const stationary = composable({ flowMode: 'stationary' })
  await stationary.suite.load()
  assert.equal(stationary.suite.canOpen(1), false)
  const classic = composable({ flowMode: 'classic', statuses: ['submitted', 'active', 'pending', 'pending'] })
  await classic.suite.load()
  assert.equal(classic.suite.redirect().name, 'PracticeListeningReview')
  assert.deepEqual(classic.suite.navSections(['q1'])[0], { section: 1, questionIds: ['q1'] })
  classic.session.status = 'completed'
  await classic.suite.load()
  assert.equal(classic.suite.afterSubmit().name, 'PracticeReadingSuiteReview')
})

test('a missing success response reopens the committed result without another send', async () => {
  for (const flowMode of ['simulation', 'classic', 'stationary']) {
    const h = composable({ flowMode })
    await h.suite.load()
    h.deps.suiteWorkflow.submit = async () => {
      h.session.sequence[0].status = 'submitted'
      h.session.currentIndex = 1
      if (flowMode === 'simulation') {
        h.session.status = 'completed'
        for (const item of h.session.sequence) item.status = 'submitted'
      }
      throw new Error('lost reply')
    }
    assert.equal(await h.suite.grade({}), null)
    const next = h.suite.afterSubmit()
    assert.equal(next.name, {
      simulation: 'PracticeReadingSuiteReview', classic: 'PracticeListening', stationary: 'PracticeListeningReview'
    }[flowMode])
  }
})

test('a failed status refresh freezes all edits and checks the receipt before retrying', async () => {
  const h = composable()
  await h.suite.load()
  let calls = 0
  h.deps.suiteWorkflow.submit = async () => { calls++; throw new Error('lost reply') }
  h.deps.readSession = async () => { throw new Error('offline') }
  await assert.rejects(h.suite.grade({}), /lost reply/)
  assert.equal(h.suite.sentLocked.value, true)
  assert.equal(h.suite.canOpen(1), false)
  h.deps.readSession = async () => ({ ...h.session, status: 'completed',
    sequence: h.session.sequence.map(item => ({ ...item, status: 'submitted' })) })
  assert.equal(await h.suite.grade({}), null)
  assert.equal(calls, 1)
  assert.equal(h.suite.sentLocked.value, false)
})

function leaveGuard({ embedded = false, flush = true } = {}) {
  const calls = []
  const context = {
    props: { embedded }, disposed: false, loading: ref(false), error: ref(''), busy: ref(false),
    window: { confirm: () => true }, t: key => key,
    reviewMode: ref(embedded), submitted: ref(false), leaving: ref(false), payload: ref({}), asset: ref({ id: 'a' }),
    attemptId: ref('listening-s-p1'), savedDestination: null,
    suite: embedded ? null : { timer: { suiteTimerReady: true }, active: true },
    flushReadingNotes: async () => flush, flushHighlightWrites: async () => true,
    notesError: ref('notes failed'), submitError: ref(''),
    useDraftLeaveGuard: (leave, changes) => Object.assign(context, { leave, changes }),
    draftQueue: { save: async () => { calls.push('save'); return true } },
    timeline: { commitPendingText: () => calls.push('commit') },
    draftClock: { pause: () => true }, pauseDraftPlayback: () => calls.push('pause')
  }
  const guard = page.slice(page.indexOf('function flushListeningDraft()'), page.indexOf('onBeforeUnmount(', page.indexOf('function flushListeningDraft()')))
  new Function(...Object.keys(context), `${fn('canWriteDraft')}; ${guard}`)(...Object.values(context))
  return { context, calls }
}

test('a failed or unfinished restoration cannot replace a suite draft on exit', async () => {
  for (const block of [
    c => { c.loading.value = true }, c => { c.error.value = 'draft read failed' },
    c => { c.suite.timer.suiteTimerReady = false }, c => { c.suite.sentLocked = true }
  ]) {
    const { context, calls } = leaveGuard()
    block(context)
    assert.equal(await context.leave(), true)
    assert.deepEqual(calls, [])
  }
  const ready = leaveGuard()
  assert.equal(await ready.context.leave(), true)
  assert.deepEqual(ready.calls, ['commit', 'pause', 'save'])
})

test('discarding a stale part bypasses a failed annotation write only after confirmation', async () => {
  const { context, calls } = leaveGuard({ flush: false })
  context.suite.outdated = true
  context.window.confirm = () => false
  assert.equal(await context.leave(), false)
  context.window.confirm = () => true
  assert.equal(await context.leave(), true)
  assert.deepEqual(calls, [])
})

test('an embedded part change waits for note writes and keeps the current part on failure', async () => {
  const { context } = leaveGuard({ embedded: true, flush: false })
  const route = part => ({ path: '/suite', query: { part } })
  assert.equal(context.changes(route('1'), route('0')), true)
  assert.equal(context.changes(route('1'), route('1')), false)
  assert.equal(await context.leave(route('1')), false)
  assert.equal(context.submitError.value, 'notes failed')
})

test('late audio events do not queue drafts while the final save or navigation is in progress', () => {
  const calls = []
  const context = {
    busy: ref(true), canWriteDraft: () => true, hydrating: false,
    suite: { attemptId: 's' }, audioTime: ref(0),
    draftQueue: { save: () => calls.push('save'), schedule: () => calls.push('schedule') }
  }
  const progress = new Function(...Object.keys(context),
    `${fn('scheduleDraftSave')}; ${fn('handleAudioProgress')}; return handleAudioProgress`)(...Object.values(context))
  const report = immediate => progress({ audioPositionMs: 35_000, immediate, trackKey: 's' })
  report(true)
  report(false)
  assert.deepEqual(calls, [])
  context.busy.value = false
  report(true)
  report(false)
  assert.deepEqual(calls, ['save', 'schedule'])
})

function switching({ saved, to = 'PracticeListening', failNavigation = false, sentLocked = false }) {
  const log = []
  const switching = ref(false)
  const context = {
    switching, busy: computed(() => switching.value), submitted: ref(false), submitError: ref(''), reviewMode: ref(false),
    suiteNav: ref(true), canWriteDraft: () => !sentLocked && !context.reviewMode.value,
    suite: {
      index: 0, active: true, sentLocked, canOpen: () => true,
      timer: { timerRunning: !sentLocked, stopPracticeTimer: () => log.push(['stop']), startPracticeTimer: () => log.push(['start']) },
      sequence: Array.from({ length: 4 }, () => ({ status: to === 'PracticeListening' ? 'active' : 'submitted' })),
      switchPart: async (index, question, position, resume) => {
        if (to === 'PracticeListening') log.push(['move', index, position?.audioPositionMs])
        return { name: to, query: { suiteContinue: resume && to === 'PracticeListening' ? '1' : undefined } }
      }
    },
    timeline: { commitPendingText() {} },
    flushListeningEdits: async () => true, isNavigationFailure: failure => Boolean(failure),
    pauseDraftPlayback: () => log.push(['pause']),
    draftQueue: { save: async () => { log.push(['save']); return saved } },
    router: { push: async location => log.push(['push', location.query.suiteContinue]), replace: async location => {
      log.push(['replace', location.query.suiteContinue])
      return failNavigation ? new Error('aborted') : undefined
    } },
    activeSection: ref(1), activeQuestionId: ref('q1'), activeQuestionOrder: ref(['q1']),
    pendingAudioPosition: ref(null), audioTime: ref(12)
  }
  const open = new Function(...Object.keys(context), `let savedDestination; ${fn('draftPosition')}; ${fn('openSuitePart')}; return openSuitePart`)(...Object.values(context))
  return { open, log, context }
}

test('switching parts saves the draft and position first', async () => {
  const h = switching({ saved: true })
  await h.open(1)
  assert.deepEqual(h.log, [['pause'], ['save'], ['move', 1, 12000], ['replace', '1']])
})

test('the suite cannot switch while the paper or its draft is still loading', async () => {
  const h = switching({ saved: true })
  h.context.suiteNav.value = false
  await h.open(2)
  assert.deepEqual(h.log, [])
})

test('a classic review can jump directly to an unsubmitted part, without touching the review draft', async () => {
  const h = switching({ saved: true })
  h.context.reviewMode.value = true
  h.context.suite.timer.timerRunning = false
  await h.open(2)
  assert.deepEqual(h.log, [['pause'], ['move', 2, undefined], ['push', '1']])
  const classic = composable({ flowMode: 'classic', statuses: ['submitted', 'active', 'pending', 'pending'] })
  classic.session.currentIndex = 1
  classic.session.timer = { running: false, anchorMs: 1234 }
  await classic.suite.load()
  await classic.suite.moveTo(2, null)
  assert.deepEqual(classic.calls.at(-1)[1], {
    suiteId: 's', assetId: 'jiufen-native-1', nextIndex: 2, position: null, timerSnapshot: classic.session.timer
  })
})

test('leaving a sent part of a classic set still moves the current part, without writing its draft', async () => {
  const h = switching({ saved: true, sentLocked: true })
  await h.open(1)
  assert.deepEqual(h.log.map(([step]) => step), ['pause', 'move', 'replace'])
  assert.equal(h.log.at(-1)[1], undefined, 'the clock is not resumed by moving on')

  // Whatever the saved clock says, progress from the sent part adds no time.
  const classic = composable({ flowMode: 'classic' })
  Object.assign(classic.session, { sentAssetIds: ['jiufen-native-1'], timer: { anchorMs: 1000, pausedOffsetMs: 500, running: true } })
  classic.session.workflow.elapsedMs = 60_000
  await classic.suite.load()
  await classic.suite.moveTo(1, null)
  const sent = classic.calls.at(-1)[1].timerSnapshot
  assert.equal(sent.running, false)
  assert.equal(sent.pausedAtMs - sent.anchorMs - sent.pausedOffsetMs, 60_000)
})

test('a failed save keeps the learner on the part', async () => {
  const h = switching({ saved: false })
  await h.open(1)
  assert.deepEqual(h.log, [['pause'], ['save']])
  assert.equal(h.context.switching.value, false)
})

test('looking at a sent part stops the suite clock, and staying restarts it', async () => {
  const review = 'PracticeListeningReview'
  for (const [options, expected] of [
    [{ saved: true }, [['pause'], ['stop'], ['save'], ['replace', undefined]]],
    [{ saved: false }, [['pause'], ['stop'], ['save'], ['start']]],
    [{ saved: true, failNavigation: true }, [['pause'], ['stop'], ['save'], ['replace', undefined], ['start']]]
  ]) {
    const h = switching({ to: review, ...options })
    await h.open(1)
    assert.deepEqual(h.log, expected)
  }
})

test('retrying the audio of a preview waits for no position to be restored', () => {
  for (const [preview, pending] of [[true, null], [false, 42]]) {
    const context = {
      isPreview: ref(preview), playOnce: ref(false), canWriteDraft: () => true,
      pendingAudioPosition: ref(null), loadPracticeAudio: () => {}
    }
    new Function(...Object.keys(context), `${fn('retryPracticeAudio')}; retryPracticeAudio(42)`)(...Object.values(context))
    assert.equal(context.pendingAudioPosition.value, pending)
  }
})

test('marks that cannot be saved are reported, not silently kept back', async () => {
  for (const [notes, highlights, saved, message] of [
    [false, true, false, 'notes failed'],
    [true, false, false, 'reading.highlights-and-selection-notes-haven-t'],
    [true, true, true, '']
  ]) {
    const context = {
      flushReadingNotes: async () => notes, flushHighlightWrites: async () => highlights,
      notesError: ref('notes failed'), submitError: ref(''), t: key => key
    }
    const flush = new Function(...Object.keys(context), `${fn('flushListeningEdits')}; return flushListeningEdits`)(...Object.values(context))
    assert.equal(await flush(), saved)
    assert.equal(context.submitError.value, message)
  }
})

test('a simulation restores the audio position through start-at, not through resume', () => {
  for (const [once, pending] of [[true, null], [false, 42]]) {
    const context = {
      readListeningDraftPosition, suite: { passage: { position: { part: 2, questionId: 'q11', audioPositionMs: 42000 } } },
      payload: ref({ questionGroups: [{ section: 2, questionIds: ['q11'] }] }), activeSection: ref(1),
      activeQuestionId: ref(''), audioTime: ref(0), pendingAudioPosition: ref(null), audioStartMs: ref(0), playOnce: ref(once)
    }
    new Function(...Object.keys(context), `let audioCheckpoint = 0; ${fn('restoreSuitePosition')}; restoreSuitePosition()`)(...Object.values(context))
    assert.equal(context.audioStartMs.value, 42000)
    assert.equal(context.audioTime.value, 42)
    assert.equal(context.pendingAudioPosition.value, pending)
  }
})

function submitting({ failed = null, expired = false, confirm = true, simulation = true } = {}) {
  const log = []
  const submitting = ref(false)
  const context = {
    reviewMode: ref(false), loading: ref(false), submitting, switching: ref(false), submitted: ref(false),
    suiteNav: ref(true), busy: computed(() => submitting.value), canWriteDraft: () => true,
    submitError: ref(''), committedReview: ref(null), submitFailed: ref(false),
    suite: {
      active: true, sentLocked: false, simulation, sequence: [], timer: { timerExpired: expired },
      session: { sequence: [1, 2] }, entry: 1, unanswered: () => 3,
      grade: async () => { log.push('grade'); return failed }, afterSubmit: () => 'review', load: async () => {}
    },
    timeline: { commitPendingText() {}, flushActiveQuestionVisit() {} },
    draftClock: { pause: () => true, start: () => log.push('restart') },
    pauseDraftPlayback: () => {}, draftQueue: { save: async () => true },
    flushListeningEdits: async () => true,
    window: { confirm: () => { log.push('confirm'); return confirm } }, t: key => key,
    submitDraft: () => ({}), collectSuiteSpelling: async parts => log.push(['collect', parts]),
    openCommittedReview: async () => log.push('open')
  }
  const submit = new Function(...Object.keys(context), `${fn('submitSuite')}; return submitSuite`)(...Object.values(context))
  return { submit, log, context }
}

test('unanswered questions are confirmed, and time running out submits without asking', async () => {
  const refused = submitting({ confirm: false })
  await refused.submit()
  assert.deepEqual(refused.log, ['confirm', 'restart'])
  const auto = submitting()
  await auto.submit({ auto: true })
  assert.deepEqual(auto.log, ['grade', ['collect', [1, 2]], 'open'])
})

test('the final write drains earlier edits and keeps answer controls frozen through grading', async () => {
  const { useDraftSaveQueue } = await import('../../../apps/writing-vue/src/modules/reading-unified/composables/useDraftSaveQueue.js')
  const h = submitting()
  const writes = []
  let release
  const held = new Promise(resolve => { release = resolve })
  const queue = useDraftSaveQueue(async () => {
    writes.push(h.context.busy.value)
    if (writes.length === 1) await held
  })
  h.context.draftQueue.save = queue.save
  h.context.suite.grade = async () => {
    assert.equal(h.context.busy.value, true)
    assert.deepEqual(writes, [false, true])
    return null
  }
  const saving = queue.save()
  await Promise.resolve()
  const pending = h.submit({ auto: true })
  assert.equal(h.context.busy.value, true)
  assert.deepEqual(h.log, [])
  release()
  await Promise.all([saving, pending])
  assert.equal(h.context.busy.value, false)
  assert.equal(h.log.at(-1), 'open')
})

test('a failed part is reported without opening review or collecting words', async () => {
  const failed = { assetId: 'jiufen-native-2', category: 'P2', message: 'offline' }
  const h = submitting({ failed, expired: true })
  await h.submit({ auto: true })
  assert.equal(h.context.submitError.value, 'reading.suite-part-submit-failed')
  assert.equal(h.context.committedReview.value, null)
  assert.deepEqual(h.log, ['grade'])
  const running = submitting({ failed })
  await running.submit()
  assert.deepEqual(running.log, ['confirm', 'grade'], 'a sent and failed suite stays stopped, as in reading')
})

test('single practice never enters the suite paths', () => {
  assert.match(page, /const suite = suiteId && !props\.embedded \? reactive\(useListeningSuite\(/)
  assert.match(page, /if \(route\.query\.suiteSessionId\) return submitSuite\(\)/)
  assert.match(page, /await restoreDraft\(savedDraft\)\n\s+draftClock\.start\(\)/)
  assert.match(fn('openPart'), /if \(!suiteNav\.value\) return selectSection\(part\)/)
})

test('leaving listening goes to history, then the set, then the listening library', () => {
  const lines = page.slice(page.indexOf('const exitRoute = suiteId'), page.indexOf('const exitLabel ='))
  const leave = (suiteId, fromHistory) => {
    const pushed = []
    new Function('suiteId', 'returnToHistory', 'router', 'route', `${lines}${fn('leaveExam')}; leaveExam()`)(
      suiteId, () => fromHistory, { push: location => pushed.push(location) }, {})
    return pushed
  }
  assert.deepEqual(leave('s', false), [{ name: 'PracticeReadingSuite', params: { sessionId: 's' } }])
  assert.deepEqual(leave('', false), [{ name: 'ListeningLibrary' }])
  assert.deepEqual(leave('s', true), [])
})

test('a listening paper opened from a history detail keeps history as its exit', t_ => {
  const previous = globalThis.window
  t_.after(() => { if (previous === undefined) delete globalThis.window; else globalThis.window = previous })
  const history = { state: {}, replaceState(state) { this.state = state } }
  globalThis.window = { history }
  let after
  installHistoryReturn({ afterEach: hook => { after = hook } })
  const list = { name: 'History', fullPath: '/history' }
  const overview = { name: 'PracticeReadingSuite', fullPath: '/reading-suite/s' }
  history.state = { position: 0, back: null }
  after(list, { fullPath: '/' })
  history.state = { position: 1, back: list.fullPath }
  after(overview, list)
  history.state = { position: 2, back: overview.fullPath }
  const paper = { name: 'PracticeListening', fullPath: '/listening/a?suiteSessionId=s' }
  after(paper, overview)
  assert.equal(historyReturnPath(paper), '/history')
})
