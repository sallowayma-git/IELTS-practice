import assert from 'node:assert/strict'
import { test } from 'node:test'
import { readFileSync } from 'node:fs'
import { createRequire } from 'node:module'
import { t as t2 } from '../../../apps/writing-vue/src/i18n/index.js'
import { isSuiteCandidate } from '../../../apps/writing-vue/src/modules/practice-listening/listeningSuite.js'
import { useListeningSuiteStart } from '../../../apps/writing-vue/src/modules/practice-listening/useListeningSuiteStart.js'
import { suiteWorkflow } from '../../../apps/writing-vue/src/api/commands.js'
import { listeningReviewRoute, toRecord } from '../../../apps/writing-vue/src/modules/history/records.js'

const require = createRequire(new URL('../../../apps/writing-vue/package.json', import.meta.url))
const vue = require('vue')
const script = name => readFileSync(new URL(`../../../apps/writing-vue/src/views/${name}`, import.meta.url), 'utf8')
  .replace(/\r\n/g, '\n').split('<script setup>')[1].split('</script>')[0].replace(/^import [^\n]*\n/gm, '')

const card = (part, extra = {}) => ({ id: `jiufen:listening:${part}`, unitId: `unit-${part}`, provider: 'jiufen', parts: [part], ...extra })

function host(t, reply) {
  const calls = []
  const previous = globalThis.window
  globalThis.window = { __TAURI_INTERNALS__: { invoke: async (command, args) => {
    calls.push([command, args])
    return reply(command, args)
  } } }
  t.after(() => {
    if (previous === undefined) delete globalThis.window
    else globalThis.window = previous
  })
  return calls
}

function suiteStart({ cards = ['P1', 'P2', 'P3', 'P4'].map(part => card(part)), connected = true } = {}) {
  const pushed = [], saved = []
  const suite = useListeningSuiteStart({
    cards: vue.ref(cards), connected: vue.ref(connected), syncing: vue.ref(false),
    preferences: { get: (_, fallback) => fallback, set: (...entry) => saved.push(entry) },
    router: { push: async target => pushed.push(target) }
  })
  return { suite, pushed, saved }
}

const startReply = command => ({
  jiufen_is_connected: true,
  suite_prepare: { sequence: [{ assetId: 'jiufen-native-1', category: 'P1' }], passages: [{ assetId: 'jiufen-native-1', fingerprint: 'f1' }], repeatedCategories: ['P1'] },
  suite_start: { activity: 'listening', sessionId: 'suite-1', sequence: [{ assetId: 'jiufen-native-1' }] }
})[command]

test('only an available single-part Jiufen set can stand for a part', () => {
  assert.equal(isSuiteCandidate(card('P4')), true)
  assert.equal(isSuiteCandidate(card('P1', { available: false })), false)
  assert.equal(isSuiteCandidate(card('P1', { parts: ['P1', 'P2'] })), false)
  assert.equal(isSuiteCandidate(card('P1', { provider: 'idictation-exam' })), false)
})

test('a random listening suite opens the first part through the shared suite commands', async t => {
  const calls = host(t, startReply)
  const { suite, pushed, saved } = suiteStart()
  suite.openSelector()
  suite.dialogEvents['update:mode']('simulation')
  await suite.submit()
  const sent = calls.filter(([command]) => command !== 'jiufen_is_connected')
  assert.deepEqual(sent.map(([command]) => command), ['suite_prepare', 'suite_start'])
  assert.deepEqual(sent[0][1].source, { activity: 'listening', selectionMode: 'random', selections: [] })
  assert.equal(sent[0][1].cmd.frequencyScope, 'all')
  assert.equal(sent[0][1].cmd.sourceScope, 'imported')
  assert.equal(sent[1][1].cmd.selectionMode, 'random')
  assert.deepEqual(sent[1][1].cmd.fingerprints, { 'jiufen-native-1': 'f1' })
  assert.deepEqual(pushed, [{ name: 'PracticeListening', params: { assetId: 'jiufen-native-1' },
    query: { suiteSessionId: 'suite-1', suiteStart: '1', suiteRepeated: 'P1' } }])
  assert.deepEqual(saved, [['listening_suite_flow_mode', 'simulation']])
})

test('a picked listening suite sends the four selections in part order', async t => {
  const calls = host(t, startReply)
  const { suite } = suiteStart()
  suite.openSelector()
  suite.method.value = 'custom'
  suite.submit()
  assert.equal(suite.open.value, false)
  for (const part of ['P3', 'P1', 'P4']) suite.pick(card(part, { title: part }))
  assert.equal(suite.ready.value, false)
  assert.equal(calls.length, 0)
  suite.pick(card('P2', { title: 'P2' }))
  await suite.confirm()
  assert.deepEqual(calls.find(([command]) => command === 'suite_prepare')[1].source, { activity: 'listening', selectionMode: 'custom',
    selections: ['P1', 'P2', 'P3', 'P4'].map(part => ({ provider: 'jiufen', assetId: `unit-${part}`, part, title: part })) })
  assert.equal(suite.draft.value, null)
})

test('a signed-out learner or an empty part blocks the suite with a reason', async t => {
  const calls = host(t, startReply)
  const signedOut = suiteStart({ connected: false }).suite
  assert.equal(signedOut.blocker.value, t2('listening.suite-login-required'))
  const missing = suiteStart({ cards: [card('P1'), card('P3'), card('P2', { parts: ['P2', 'P3'] })] }).suite
  assert.match(missing.blocker.value, /P2 \/ P4/)
  missing.openSelector()
  await missing.submit()
  assert.equal(missing.open.value, true, 'a blocked set stays in the dialog')
  missing.method.value = 'custom'
  missing.submit()
  assert.equal(missing.draft.value, null)
  assert.equal(calls.length, 0)
})

test('a local passage in a mixed set never asks the frontend to restore a provider session', async t => {
  const suite = { sessionId: 'mixed', updatedAt: 'v1', workflow: {}, flowMode: 'classic',
    sequence: [{ assetId: 'local-p1' }, { assetId: 'jiufen-native-2' }] }
  const calls = host(t, command => {
    if (command !== 'suite_submit') throw new Error('offline')
    return { suite, failed: null }
  })
  const result = await suiteWorkflow.submitAnswers(suite, { assetId: 'local-p1', answers: { q1: 'stale' } })
  assert.equal(result.failed, null)
  assert.deepEqual(calls, [['suite_submit', {
    suiteId: 'mixed', assetId: 'local-p1', expectedUpdatedAt: 'v1', revisions: undefined
  }]])
})

test('a provider grade failure can be retried against the same frozen version', async t => {
  const failed = { assetId: 'jiufen-native-2', category: 'P2', message: 'expired' }
  const suite = { sessionId: 's', updatedAt: 'v1', workflow: {}, flowMode: 'simulation' }
  const replies = [failed, null]
  const calls = host(t, () => ({ suite, submitted: [], failed: replies.shift() }))
  assert.deepEqual((await suiteWorkflow.submitAnswers(suite)).failed, failed)
  assert.equal((await suiteWorkflow.submitAnswers(suite)).failed, null)
  assert.deepEqual(calls[0], calls[1])
})

test('listening suite history rows lead where reading suite rows lead', () => {
  const row = { id: 's', suiteId: 's', activity: 'listening', status: 'completed', title: 'set' }
  assert.deepEqual(listeningReviewRoute(row), { name: 'PracticeReadingSuiteReview', params: { sessionId: 's' } })
  assert.deepEqual(listeningReviewRoute({ ...row, status: 'active' }), { name: 'PracticeReadingSuite', params: { sessionId: 's' } })
  assert.equal(toRecord({ ...row, status: 'active', suiteProgress: 2 }).subtitle,
    t2('history.listening-set', { p0: t2('history.listening-running-set', { done: 2 }) }))
  assert.deepEqual(listeningReviewRoute({ id: 'a', sessionId: 'a', assetId: 'x' }),
    { name: 'PracticeListeningReview', params: { assetId: 'x', attemptId: 'a' } })
})

test('the merged review opens each listening part with a single suite response', async () => {
  const calls = [], route = vue.reactive({ query: {} })
  let mount
  const passages = [1, 2, 3, 4].map(n => ({
    entry: { assetId: `jiufen-native-${n}`, attemptId: `listening-s-p${n}`, category: `P${n}` },
    detail: { attempt: { answers: [] } }, resourceAvailable: true, displayMap: { q1: String(n * 10 - 9) }
  }))
  const page = vue.effectScope().run(() => new Function('deps', `with (deps) {
    ${script('PracticeReadingSuiteReviewPage.vue')}
    return { listening, listeningPageProps, readingPageProps, selectPart }
  }`)({
    ...vue, t: t2,
    defineProps: () => ({ sessionId: 's' }),
    useRoute: () => route,
    useRouter: () => ({ replace: ({ query }) => { route.query = query } }),
    onMounted: fn => { mount = fn },
    onBeforeUnmount: () => {},
    normalizeQuestionId: value => String(value ?? '').trim(),
    readingCoachSettingsApi: { getEnabled: async () => assert.fail('listening has no suite AI review') },
    suiteWorkflow: {
      review: async () => {
        calls.push('review')
        return { suite: { activity: 'listening', status: 'completed', aggregate: {}, sequence: passages.map(p => p.entry) }, passages }
      },
      compare: async () => ({ attempts: [] })
    }
  }))
  await mount()
  assert.deepEqual(calls, ['review'])
  assert.equal(page.readingPageProps.value, null)
  assert.deepEqual(page.listeningPageProps.value, { assetId: 'jiufen-native-1', attemptId: 'listening-s-p1', displayMap: { q1: '1' }, embedded: true })
  page.selectPart(3)
  assert.deepEqual(page.listeningPageProps.value, { assetId: 'jiufen-native-4', attemptId: 'listening-s-p4', displayMap: { q1: '31' }, embedded: true })
})
