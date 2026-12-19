import { t } from '../../../apps/writing-vue/src/i18n/index.js'

import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { createRequire } from 'node:module'
import { test } from 'node:test'

const appRequire = createRequire(new URL('../../../apps/writing-vue/package.json', import.meta.url))
const vue = appRequire('vue')
const ts = appRequire('typescript')
const read = path => readFileSync(new URL('../../../apps/writing-vue/src/' + path, import.meta.url), 'utf8')

function node(type, text = '') {
  return { type, text, props: {}, children: [], parent: null }
}

const renderer = vue.createRenderer({
  createElement: type => node(type),
  createText: text => node('#text', text),
  createComment: text => node('#comment', text),
  setText(node, text) { node.text = text },
  setElementText(node, text) { node.text = text; node.children = [] },
  parentNode: node => node.parent,
  nextSibling: node => node.parent?.children[node.parent.children.indexOf(node) + 1],
  patchProp(node, name, oldValue, value) { node.props[name] = value },
  insert(node, parent, anchor) {
    const index = anchor ? parent.children.indexOf(anchor) : parent.children.length
    parent.children.splice(index, 0, node)
    node.parent = parent
  },
  remove(node) {
    node.parent.children.splice(node.parent.children.indexOf(node), 1)
    node.parent = null
  }
})

const findAll = (node, predicate) => [
  ...(predicate(node) ? [node] : []),
  ...node.children.flatMap(child => findAll(child, predicate))
]
const nodeText = node => node.type === '#comment' ? '' : node.text + node.children.map(nodeText).join('')
const buttons = (root, label) => findAll(root, child => child.type === 'button' && nodeText(child).trim() === label)
const settle = async () => { await new Promise(setImmediate); await vue.nextTick() }

function mountFragment(template, setup) {
  const root = node('root')
  const app = renderer.createApp({ template, setup: () => ({ t, ...setup() }) })
  app.component('RouterLink', { props: ['to'], setup: ({ to }, { slots }) => () => vue.h('a', { to }, slots.default?.()) })
  app.mount(root)
  return root
}

test('endless list and per-session cancellation use separate retry actions', async () => {
  const source = read('views/PracticeLibraryPage.vue')
  const sectionStart = source.indexOf('<section v-if="activeEndless')
  const sectionEnd = source.indexOf('</section>', sectionStart) + '</section>'.length
  const states = source.slice(source.indexOf('const activeEndless ='), source.indexOf('\n', source.indexOf('const endingEndless =')))
  const actions = source.slice(source.indexOf('async function loadActiveEndless()'), source.indexOf('function normalizeSuiteFlowMode('))
  const createState = new Function(
    'ref', 'isTauriRuntime', 'listActiveEndless', 'cancelEndless', 'libraryFailureMessage', 't',
    states + '\n' + actions + '\nreturn { activeEndless, endlessLoadError, loadingActiveEndless, endlessCancelErrors, endingEndless, loadActiveEndless, endSavedEndless }'
  )
  const cancelled = []
  let reads = 0
  const state = createState(vue.ref, () => true, async () => {
    if (++reads === 1) throw new Error('offline')
    return [{ id: 's1', currentAssetId: 'a' }, { id: 's2', currentAssetId: 'b' }]
  }, async id => {
    cancelled.push(id)
    if (cancelled.length === 1) throw new Error('busy')
  }, (message, error) => [message, error.message].join(' '), t)
  const root = mountFragment(source.slice(sectionStart, sectionEnd), () => ({ ...state, readingAssets: [] }))
  await state.loadActiveEndless()
  await settle()
  assert.match(nodeText(root), /读取无尽练习失败 offline/)
  buttons(root, '重试读取')[0].props.onClick()
  await settle()
  assert.equal(reads, 2)

  buttons(root, '结束')[1].props.onClick()
  await settle()
  assert.match(nodeText(root), /结束无尽练习失败 busy/)
  assert.match(nodeText(root), /继续b/)
  buttons(root, '重试结束')[0].props.onClick()
  await settle()
  assert.deepEqual(cancelled, ['s2', 's2'])
  assert.equal(reads, 2)
  assert.match(nodeText(root), /继续a/)
  assert.doesNotMatch(nodeText(root), /继续b|结束无尽练习失败/)
})

function loadReadingModeFlow(cancelEndless) {
  const mocks = {
    vue,
    '@/api/tauri-bridge.js': { isTauriRuntime: () => true },
    '@/api/suite-workflow.js': {},
    '@/api/modes-repository.js': { cancelEndless },
    './readingModeFlowCore.js': {}
  }
  const compiled = ts.transpileModule(read('modules/practice-reading/useReadingModeFlow.ts'), {
    compilerOptions: { module: ts.ModuleKind.CommonJS, target: ts.ScriptTarget.ES2022 }
  }).outputText
  const exports = {}
  new Function('require', 'exports', compiled)(name => name.endsWith('/i18n/index.js') ? { t } : mocks[name], exports)
  return exports.useReadingModeFlow
}

test('an outdated reading still shows an exit failure and can retry its session', async () => {
  const source = read('views/PracticeReadingPage.vue')
  const start = source.indexOf('<div v-if="isEndlessMode" class="endless-message"')
  const end = source.indexOf('<p v-if="reviewLoadError"', start)
  const cancelled = []
  const routes = []
  const leaving = vue.ref(false)
  const submitError = vue.ref('')
  const endlessNextAssetId = vue.ref('')
  const flow = loadReadingModeFlow(async id => {
    cancelled.push(id)
    if (cancelled.length === 1) throw new Error('busy')
  })({
    router: { push: async route => { routes.push(route) } },
    returnRoute: { name: 'PracticeLibrary' },
    leaving,
    submitError,
    isEndlessMode: true,
    isMemorizeMode: false,
    activeEndlessSessionId: 'outdated-session',
    endlessNextAssetId,
    endlessCountdown: vue.ref(0),
    flushDraft: async () => true
  })
  const root = mountFragment(source.slice(start, end), () => ({
    ...flow, leaving, submitError, endlessNextAssetId, isEndlessMode: true, pendingSingleReview: false, pendingCompletedSuiteReview: false, endlessStatusText: '无尽练习',
    unavailableVersion: true, activeSuiteSessionId: '', asset: {}, error: '', loading: false,
    loadAsset() {}, requestedDraftAttemptId: '', highlightRestoreWarning: '', snapshotMessage: ''
  }))
  buttons(root, '退出无尽模式')[0].props.onClick()
  await settle()
  assert.match(nodeText(root), /旧版题面已不可用/)
  assert.match(nodeText(root), /无尽模式退出失败/)
  assert.deepEqual(routes, [])
  buttons(root, '退出无尽模式')[0].props.onClick()
  await settle()
  assert.deepEqual(cancelled, ['outdated-session', 'outdated-session'])
  assert.deepEqual(routes, [{ name: 'PracticeLibrary' }])
})

test('update dialog links the exact draft, suite and endless sessions by title', () => {
  const source = read('modules/settings/UpdateManagerDialog.vue')
  const start = source.indexOf('<div v-if="readingUpdateBlockers.length"')
  const end = source.indexOf('</div>', start) + '</div>'.length
  const helperStart = source.indexOf('const readingUpdateBlockers =')
  const helperEnd = source.indexOf('const CONTENT_LABELS', helperStart)
  const updates = { state: { content: { results: [{ readingBlockers: [
    { title: 'Regular passage', assetId: 'a', mode: 'single', attemptId: 'older-draft' },
    { title: 'Suite passage', assetId: 'b', mode: 'suite', sessionId: 'suite-9' },
    { title: 'Endless passage', assetId: 'c', mode: 'endless', sessionId: 'endless-7' }
  ] }] } } }
  const createState = new Function('computed', 'updates', 't',
    source.slice(helperStart, helperEnd) + '\nreturn {readingUpdateBlockers, readingUpdateBlockerHint, readingUpdateBlockerRoute}')
  const root = mountFragment(source.slice(start, end), () => createState(vue.computed, updates, t))
  assert.match(nodeText(root), /Regular passage · a.*清空作答/)
  assert.match(nodeText(root), /Suite passage · b.*放弃本套/)
  assert.match(nodeText(root), /Endless passage · c.*退出无尽/)
  assert.deepEqual(findAll(root, node => node.type === 'a').map(node => node.props.to), [
    { name: 'PracticeReading', params: { assetId: 'a' }, query: { draftAttemptId: 'older-draft' } },
    { name: 'PracticeReadingSuite', params: { sessionId: 'suite-9' }, query: { resolveReadingUpdate: '1' } },
    { name: 'PracticeReading', params: { assetId: 'c' }, query: { mode: 'endless', endlessSessionId: 'endless-7' } }
  ])
})

test('the bank dialog allows cancellation up to the switch and protects the switch itself', async () => {
  const source = read('modules/settings/UpdateManagerDialog.vue')
  const start = source.indexOf('<section v-if="updates.availableContent')
  const end = source.indexOf('</section>', start) + '</section>'.length
  let cancelled = 0
  const content = vue.reactive({ downloading: true, installing: false, cancelling: false })
  const updates = {
    state: { content },
    contentBusy: vue.computed(() => content.downloading || content.installing),
    availableContent: vue.ref([{ id: 'reading', title: 'Reading', size: 1024 }]),
    contentProgressPercent: vue.ref(50),
    cancelContent() { cancelled++ }
  }
  const root = mountFragment(source.slice(start, end), () => ({
    updates, formatBytes: value => String(value), updateBusy: updates.contentBusy
  }))
  const cancel = () => buttons(root, t('updates.cancel-content-download'))
  assert.equal(cancel().length, 1)
  cancel()[0].props.onClick()
  assert.equal(cancelled, 1)
  content.cancelling = true
  await settle()
  assert.equal(cancel()[0].props.disabled, true)
  Object.assign(content, { downloading: false, cancelling: false, installing: true })
  await settle()
  assert.equal(cancel().length, 0)
  assert.equal(buttons(root, t('settings.updating'))[0].props.disabled, true)
})


test('a still-readable suite can be ended after confirming its own session', async () => {
  const source = read('views/PracticeReadingSuitePage.vue')
  const start = source.lastIndexOf('<button ', source.indexOf('route.query.resolveReadingUpdate'))
  const end = source.indexOf('</button>', start) + '</button>'.length
  const handlerStart = source.indexOf('async function closeSuite()')
  const handlerEnd = source.indexOf('async function openPassage(', handlerStart)
  const suite = vue.ref({ sessionId: 'blocking-suite', status: 'active' })
  const unavailableVersion = vue.ref(false)
  const closing = vue.ref(false)
  const loading = vue.ref(false)
  const error = vue.ref('')
  const route = vue.reactive({ query: {} })
  const cancelled = []
  let confirmed = false
  const createHandler = new Function('suite', 'unavailableVersion', 'closing', 'loading', 'error', 'window', 'practiceReadingSuite', 't',
    source.slice(handlerStart, handlerEnd) + '\nreturn closeSuite')
  const closeSuite = createHandler(suite, unavailableVersion, closing, loading, error,
    { confirm: () => confirmed }, {
      async cancel(id) { cancelled.push(id); return { sessionId: id, status: 'cancelled' } }
    }, t)
  const root = mountFragment(source.slice(start, end), () => ({ suite, unavailableVersion, closing, loading, route, closeSuite }))
  assert.equal(buttons(root, '结束这套练习').length, 0)
  route.query.resolveReadingUpdate = '1'
  await settle()
  buttons(root, '结束这套练习')[0].props.onClick()
  await settle()
  assert.deepEqual(cancelled, [])
  confirmed = true
  buttons(root, '结束这套练习')[0].props.onClick()
  await settle()
  assert.deepEqual(cancelled, ['blocking-suite'])
  assert.equal(buttons(root, '结束这套练习').length, 0)
})
