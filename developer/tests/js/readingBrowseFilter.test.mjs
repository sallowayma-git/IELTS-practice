import assert from 'node:assert/strict'
import { test } from 'node:test'
import { readFileSync } from 'node:fs'
import { createRequire } from 'node:module'
import { lanBlocksSource, lanSources } from '../../../apps/writing-vue/src/utils/lan-mode.js'
import * as browseFilters from '../../../apps/writing-vue/src/modules/practice-reading/browseFilters.js'
import * as jiufenReading from '../../../plug/jiufen/readingCatalog.js'
import * as jiufenHotlist from '../../../plug/jiufen/hotlist.js'
import { suiteWorkflow } from '../../../apps/writing-vue/src/api/commands.js'
import { mergeLibraryProgress } from '../../../apps/writing-vue/src/modules/practice-library/libraryProgress.js'
import { startSuite } from '../../../apps/writing-vue/src/modules/practice-library/startSuite.js'
import { hasReadingPracticePayload } from '../../../apps/writing-vue/src/modules/practice-reading/readingAssetCore.js'
import { QUESTION_KIND_LABELS } from '../../../apps/writing-vue/src/modules/practice-reading/readingTags.js'
import { beginReadingLibraryQueue, supportsReadingLibraryProgress } from '../../../apps/writing-vue/src/modules/practice-reading/readingLibraryQueue.js'
import { useSuiteSetup } from '../../../apps/writing-vue/src/modules/practice-library/useSuiteSetup.js'

const view = readFileSync(new URL('../../../apps/writing-vue/src/views/PracticeLibraryPage.vue', import.meta.url), 'utf8')
const script = view.split('<script setup>')[1].split('</script>')[0]
  .replace(/^import[\s\S]*?from ['"][^'"]+['"]\r?\n/gm, '')
const appRequire = createRequire(new URL('../../../apps/writing-vue/package.json', import.meta.url))
const { ref, reactive, computed, watch, nextTick, effectScope } = appRequire('vue')
const assets = [
  { id: 'judgement-1', title: 'Animal intelligence 动物智力', sourceKind: 'builtin', activity: 'reading', category: 'P1', frequency: 'high', questionKinds: ['judgement'] },
  { id: 'completion-1', title: 'River restoration', sourceKind: 'builtin', activity: 'reading', category: 'P2', frequency: 'medium', questionKinds: ['completion'] },
  { id: 'mixed-1', title: 'Ancient transport', sourceKind: 'builtin', activity: 'reading', category: 'P3', frequency: 'low', questionKinds: ['judgement', 'completion'] }
]

async function flushVue() {
  await nextTick()
  await nextTick()
}

// Execute the actual page with Vue reactivity, watchers and mount callback.
// The router, preference store, repository and DOM are external test doubles.
async function browseState(t, {
  query = { view: 'browse', kind: 'judgement', from: 'weekly-report' },
  remote = [],
  local = assets,
  getPracticeLibraryProgress = async () => [],
  start = startSuite,
  readers = [],
  exams = [],
  savedPreferences = {}
} = {}) {
  const route = reactive({ query: { ...query } })
  const navigations = []
  const scope = effectScope()
  t.after(() => scope.stop())
  let mounted
  const deps = {
    ...browseFilters,
    ...jiufenReading,
    ...jiufenHotlist,
    remoteCards: () => ref(remote),
    readerCards: ref(readers),
    examCards: ref(exams),
    QUESTION_KIND_LABELS, lanBlocksSource, lanSources,
    ref, computed, watch, nextTick,
    onMounted: callback => { mounted = callback }, onBeforeUnmount: () => {},
    document: { querySelectorAll: () => [], querySelector: () => null },
    useRoute: () => route,
    useRouter: () => ({ push: target => navigations.push(target), replace: async target => {
      navigations.push(target)
      route.query = target.query
    } }),
    useTauriPreferences: () => ({
      hydrate: async () => {},
      set: () => {},
      get: (key, fallback) => key === 'browse_view_preferences_v2' ? savedPreferences : fallback
    }),
    readingLibraryApi: { listAssets: async () => ({ data: local }) },
    openNativeUnit: async card => ({ name: 'PracticeReading', params: { assetId: `jiufen-native-${card.unitId}` } }),
    beginReadingLibraryQueue, supportsReadingLibraryProgress,
    getPracticeLibraryProgress, mergeLibraryProgress,
    useSuiteSetup, hasReadingPracticePayload, startSuite: start, suiteWorkflow: { ...suiteWorkflow, active: async () => [] },
    isTauriRuntime: () => true, listActiveEndless: async () => [],
    listArchivedReading: async () => [],
    formatTodayLabel: () => 'Today',
    usePracticeClock: () => ({ today: ref('2026-12-13') })
  }
  const state = scope.run(() => new Function(...Object.keys(deps), `${script}
    return { readingAssets, filteredReadingAssets, questionKind, questionKindLabel,
      selectedType, selectedCategory, frequencyFilter, hotlistOnly, keyword, sortMode,
      readingCompletionFilter, libraryProgress, refreshLibraryProgress,
      customSuiteSource, suiteDialogEvents, confirmCustomSuiteSelection, customSuiteReady, suiteError,
      sourceFilter, clearQuestionKind, clearSearch, loadAssets, activeView, handleBrowsePrimaryAction, hotlistSkipped };
  `)(...Object.values(deps)))
  await mounted()
  await flushVue()
  return { ...state, route, navigations }
}

const ids = state => state.filteredReadingAssets.value.map(asset => asset.id)

test('Academic reading has its own source and the whole exam matches each Part', async t => {
  const state = await browseState(t, {
    query: { view: 'browse' },
    readers: [{ id: 'reader', title: '精读', activity: 'reading', provider: 'idictation', category: 'P2' }],
    exams: [{ id: 'exam', title: '剑雅21 Test 1', activity: 'reading', provider: 'idictation-exam',
      category: '整套', parts: ['P1', 'P2', 'P3'] }]
  })
  state.sourceFilter.value = 'idictation-exam'
  for (const part of ['P1', 'P2', 'P3']) {
    state.selectedCategory.value = part
    assert.deepEqual(ids(state), ['exam'])
  }
  state.sourceFilter.value = 'idictation'
  state.selectedCategory.value = 'P2'
  assert.deepEqual(ids(state), ['reader'])
})

test('weekly judgement link can return to all and search a completion-only asset', async t => {
  const state = await browseState(t)
  assert.equal(state.questionKindLabel.value, '判断')
  assert.deepEqual(ids(state), ['judgement-1', 'mixed-1'])
  state.selectedCategory.value = 'P1'
  state.keyword.value = 'River restoration'
  assert.deepEqual(ids(state), [])

  state.selectedCategory.value = 'all'
  await state.clearQuestionKind()
  await flushVue()

  assert.equal(state.selectedCategory.value, 'all')
  assert.equal(state.questionKindLabel.value, '')
  assert.deepEqual(state.route.query, { view: 'browse', from: 'weekly-report' })
  assert.equal(state.keyword.value, 'River restoration')
  assert.deepEqual(ids(state), ['completion-1'])
  state.clearSearch()
  await flushVue()
  assert.deepEqual(ids(state), ['judgement-1', 'completion-1', 'mixed-1'])
})

test('clear question kind removes only the targeted filter and keeps other browse controls', async t => {
  const state = await browseState(t)
  state.selectedType.value = 'reading'
  state.selectedCategory.value = 'P2'
  state.frequencyFilter.value = 'medium'
  state.sortMode.value = 'difficulty-desc'
  state.keyword.value = 'River'
  assert.deepEqual(ids(state), [])

  await state.clearQuestionKind()
  await flushVue()

  assert.equal(state.selectedType.value, 'reading')
  assert.equal(state.selectedCategory.value, 'P2')
  assert.equal(state.frequencyFilter.value, 'medium')
  assert.equal(state.sortMode.value, 'difficulty-desc')
  assert.equal(state.keyword.value, 'River')
  assert.deepEqual(ids(state), ['completion-1'])
  await state.clearQuestionKind()
  assert.equal(state.navigations.length, 1)
})

test('reading type and search clear preserve the visible question-kind constraint', async t => {
  const state = await browseState(t)
  state.keyword.value = 'River'
  state.selectedType.value = 'reading'
  assert.equal(state.questionKindLabel.value, '判断')
  assert.deepEqual(ids(state), [])
  state.clearSearch()
  await flushVue()
  assert.deepEqual(ids(state), ['judgement-1', 'mixed-1'])
  assert.equal(state.navigations.length, 0)
})

test('route changes recompute the active kind and asset set without stale state', async t => {
  const state = await browseState(t)
  state.route.query.kind = 'completion'
  assert.equal(state.questionKindLabel.value, '填空')
  assert.deepEqual(ids(state), ['completion-1', 'mixed-1'])
  delete state.route.query.kind
  assert.equal(state.questionKindLabel.value, '')
  assert.deepEqual(ids(state), ['judgement-1', 'completion-1', 'mixed-1'])
})

test('saved browse position restores once per visit and cannot override user filter changes', async t => {
  const state = await browseState(t, { savedPreferences: {
    autoScrollEnabled: true,
    lastAssetId: 'judgement-1',
    lastType: 'reading',
    lastCategory: 'P1',
    lastKeyword: 'Animal'
  } })
  assert.equal(state.selectedType.value, 'reading')
  assert.equal(state.selectedCategory.value, 'P1')
  assert.equal(state.keyword.value, 'Animal')
  assert.deepEqual(ids(state), ['judgement-1'])

  state.selectedCategory.value = 'all'
  await state.clearQuestionKind()
  state.keyword.value = 'River'
  await flushVue()
  assert.equal(state.selectedCategory.value, 'all')
  assert.equal(state.keyword.value, 'River')
  assert.equal(state.questionKindLabel.value, '')
  assert.deepEqual(ids(state), ['completion-1'])

  // Retrying the asset load in this visit must not reapply old preferences.
  await state.loadAssets()
  await flushVue()
  assert.equal(state.keyword.value, 'River')
  assert.deepEqual(ids(state), ['completion-1'])

  // Navigating away and returning is a new browse visit and still restores.
  state.route.query.view = 'overview'
  await flushVue()
  state.route.query.view = 'browse'
  await flushVue()
  assert.equal(state.selectedType.value, 'reading')
  assert.equal(state.selectedCategory.value, 'P1')
  assert.equal(state.keyword.value, 'Animal')
  assert.deepEqual(ids(state), ['judgement-1'])
})

test('source and Part filters combine across local and synced cards', async t => {
  const remote = [{id: 'jiufen:reading:9', title: 'Online practice', provider: 'jiufen', activity: 'reading', parts:['P2'],category:'P2'}]
  const state = await browseState(t,{remote,query:{view:'browse'}})
  state.selectedCategory.value = 'P2'
  assert.equal(ids(state).length,2)
  state.sourceFilter.value='jiufen'
  assert.deepEqual(ids(state),['jiufen:reading:9'])
  state.selectedCategory.value = 'P3'
  assert.deepEqual(ids(state),[])
})

test('hotlist combines with source, Part, frequency and search and clears independently', async t => {
  const remote = [
    { id:'hot', title:'Online hot article', provider:'jiufen', activity:'reading', parts:['P1','P2'],
      category:'P1 / P2', frequency:'high', hotlist:[{part:'P2',rank:2}] },
    { id:'plain', title:'普通高频热榜标题', provider:'jiufen', activity:'reading', parts:['P2'], category:'P2', frequency:'high' }
  ]
  const state = await browseState(t, {remote,query:{view:'browse'}})
  state.hotlistOnly.value = true
  assert.deepEqual(ids(state), ['hot'])
  state.selectedCategory.value = 'P1'
  assert.deepEqual(ids(state), [], 'only the ranked Part matches')
  state.selectedCategory.value = 'P2'
  state.frequencyFilter.value = 'high'
  assert.deepEqual(ids(state), ['hot'])
  state.sourceFilter.value = 'local'
  assert.deepEqual(ids(state), [])
  state.sourceFilter.value = 'jiufen'
  state.keyword.value = 'missing'
  assert.deepEqual(ids(state), [])
  state.keyword.value = ''
  state.hotlistOnly.value = false
  assert.deepEqual(new Set(ids(state)), new Set(['hot','plain']))
})

const zjia = { id: 'zjia', title: 'Z家阅读12月高频' }
const jiufenCard = (unitId, title, part, extras = {}) => ({
  id: `jiufen:reading:${unitId}`, unitId, title, parts: [part], category: part,
  provider: 'jiufen', activity: 'reading', albums: [zjia], ...extras
})

test('an unverified title match keeps the original online card, progress and practice link', async t => {
  const remote = [jiufenCard('animal', 'ANIMAL Intelligence!', 'P1', {
    available: true,
    averageAccuracy: 0.7385,
    hotlist: [{ part: 'P1', rank: 2, averageAccuracy: 0.72 }]
  })]
  const state = await browseState(t, {
    remote, query: { view: 'browse' }, local: [{ ...assets[0], contentRef: 'animal.json' }],
    getPracticeLibraryProgress: async () => [{ assetId: remote[0].id, attemptCount: 1 }]
  })
  assert.deepEqual(new Set(ids(state)), new Set(['judgement-1', remote[0].id]))
  state.readingCompletionFilter.value = 'done'
  assert.deepEqual(ids(state), [remote[0].id])
  state.readingCompletionFilter.value = 'all'
  state.sourceFilter.value = 'zjia-reading'
  assert.deepEqual(ids(state), [remote[0].id])
  state.hotlistOnly.value = true
  const card = state.filteredReadingAssets.value[0]
  assert.equal(card.unitId, 'animal')
  assert.equal(card.provider, 'jiufen')
  assert.equal(jiufenHotlist.catalogAverageAccuracy(card, 'P1'), '72%')
  await state.handleBrowsePrimaryAction(card)
  assert.deepEqual(state.navigations, [{ name: 'PracticeReading', params: { assetId: 'jiufen-native-animal' }, query: {} }])
})

test('random composition on the overview waits for verified copies and progress', async t => {
  const local = [{ ...assets[0], id: 'p1-medium-63', contentRef: 'local.json' }]
  const remote = [jiufenCard('2017137445860642818', 'Online', 'P1', { available: false })]
  const calls = []
  const state = await browseState(t, {
    query: {}, local, remote,
    getPracticeLibraryProgress: async () => [{ assetId: remote[0].id, attemptCount: 1 }],
    start: async (_, { completedCopies }) => calls.push(completedCopies)
  })
  await state.suiteDialogEvents.confirm()
  assert.deepEqual(calls, [[local[0].id]])
})

test('receipt recovery refreshes a verified local card even when the previous read was in flight', async t => {
  const local = [{ ...assets[0], id: 'p1-medium-63', contentRef: 'local.json' }]
  const remote = [jiufenCard('2017137445860642818', 'Online', 'P1', { available: false })]
  let finishOldRead
  let reads = 0
  const state = await browseState(t, {
    local, remote, query: { view: 'browse' },
    getPracticeLibraryProgress: async () => {
      if (++reads === 1) return new Promise(resolve => { finishOldRead = resolve })
      return [{ assetId: remote[0].id, attemptCount: 1 }]
    }
  })
  const refreshed = state.refreshLibraryProgress()
  finishOldRead([])
  await refreshed
  state.readingCompletionFilter.value = 'done'
  assert.deepEqual(ids(state), [local[0].id])
  assert.equal(state.libraryProgress.value.get(local[0].id).attemptCount, 1)
  const card = state.filteredReadingAssets.value[0]
  assert.equal(card.available, undefined, 'remote access does not disable the local resource')
  await state.handleBrowsePrimaryAction(card)
  assert.deepEqual(state.navigations, [{ name: 'PracticeReading', params: { assetId: local[0].id }, query: {} }])
})

test('the shared draft panel notifies both libraries only after a receipt was recovered', async () => {
  const drafts = readFileSync(new URL('../../../apps/writing-vue/src/components/JiufenDrafts.vue', import.meta.url), 'utf8')
    .split('<script setup>')[1].split('</script>')[0].replace(/^import .*$/gm, '')
  for (const channel of ['reading', 'listening']) {
    const events = []
    const deps = {
      computed, ref, onMounted: () => {}, isTauri: () => true, t: key => key,
      defineProps: () => ({ channel }), defineEmits: () => event => events.push(event),
      resolveApiErrorMessage: failure => failure.message,
      jiufen: {
        draftAssets: async () => [],
        recover: async (scope, assetId, attemptId) => {
          assert.equal(scope, channel)
          assert.equal(assetId, 'asset')
          if (attemptId === 'pending') throw new Error('Still waiting')
          return { score: { correct: 1, total: 1 } }
        }
      }
    }
    const recover = new Function(...Object.keys(deps), `${drafts}; return recover`)(...Object.values(deps))
    await recover({ assetId: 'asset', pendingAttemptId: 'pending' })
    assert.deepEqual(events, [])
    await recover({ assetId: 'asset', pendingAttemptId: 'received' })
    assert.deepEqual(events, ['recovered'])
  }
})

test('a verified ID still requires the matching single Part and a built-in practice card', () => {
  const { combineJiufenReading } = jiufenReading
  const remote = [jiufenCard('2017137445860642818', 'Online', 'P1')]
  const local = { ...assets[0], id: 'p1-medium-63' }
  const imported = { ...local, sourceKind: 'imported' }
  const mismatched = { ...local, category: 'P2' }
  for (const [locals, online] of [
    [[{ ...local, pdfOnly: true }], remote],
    [[imported], remote],
    [[mismatched], remote],
    [[local], [{ ...remote[0], parts: ['P1', 'P2'] }]]
  ]) {
    assert.equal(combineJiufenReading(locals, online).length, locals.length + online.length)
  }
})

test('Z家 selection combines verified local passages with available online singles through the shared suite flow', async t => {
  const local = [
    { ...assets[0], id: 'p1-medium-63', contentRef: 'first.json' },
    { ...assets[1], id: 'p2-low-140', contentRef: 'second.json' },
    { ...assets[2], contentRef: 'unverified.json' }
  ]
  const remote = [
    jiufenCard('2017137445860642818', 'First', 'P1', { available: false }),
    jiufenCard('2017137445936140291', 'Second', 'P2', { available: true }),
    jiufenCard('third', local[2].title, 'P3', { available: true }),
    jiufenCard('locked', 'Locked', 'P3', { available: false }),
    jiufenCard('whole', 'Whole', 'P3', { available: true, parts: ['P1', 'P2', 'P3'] }),
    jiufenCard('other', 'Other', 'P3', { available: true, albums: [] })
  ]
  const state = await browseState(t, { local, remote, query: { view: 'browse' } })
  state.suiteDialogEvents['update:method']('custom')
  state.suiteDialogEvents.confirm()
  state.customSuiteSource.value = 'zjia-reading'
  assert.deepEqual(ids(state), [local[0].id, local[1].id, remote[2].id])
  for (const card of state.filteredReadingAssets.value) await state.handleBrowsePrimaryAction(card)
  assert.equal(state.customSuiteReady.value, true)

  const previous = globalThis.window
  t.after(() => { if (previous === undefined) delete globalThis.window; else globalThis.window = previous })
  const calls = []
  const sequence = [local[0].id, local[1].id, 'jiufen-native-third'].map(assetId => ({ assetId }))
  globalThis.window = { __TAURI_INTERNALS__: { invoke: async (command, args) => {
    if (command === 'jiufen_is_connected') return true
    calls.push([command, args.source || args.cmd])
    if (command === 'suite_prepare') return { sequence, passages: sequence.map(row => ({ ...row, fingerprint: 'v1' })) }
    if (command === 'suite_start') return { sequence, sessionId: 'zjia' }
    throw new Error(command)
  } } }
  await state.confirmCustomSuiteSelection()
  assert.equal(state.suiteError.value, '')
  assert.deepEqual(calls.map(([command]) => command), ['suite_prepare', 'suite_start'])
  assert.deepEqual(calls[0][1].selections, [
    { provider: 'local', assetId: local[0].id, part: 'P1', title: local[0].title },
    { provider: 'local', assetId: local[1].id, part: 'P2', title: local[1].title },
    { provider: 'jiufen', assetId: 'third', part: 'P3', title: remote[2].title }
  ])
  assert.deepEqual(calls[1][1].sequence, sequence)
  assert.equal(state.navigations.at(-1).query.suiteSessionId, 'zjia')
})

test('a verified unit ID selects its audited local version despite title ambiguity', () => {
  const title = 'A Brief History of Humans and Food'
  const local = [{ ...assets[0], id: 'p1-medium-63', title }, { ...assets[0], id: 'different-version', title }]
  const remote = [jiufenCard('2017137445860642818', title, 'P1', { averageAccuracy: 0.7385 })]
  const cards = jiufenReading.combineJiufenReading(local, remote)
  assert.deepEqual(cards.map(card => card.id), ['p1-medium-63', 'different-version'])
  assert.equal(cards[0].jiufenUnitId, '2017137445860642818')
  assert.equal(jiufenHotlist.catalogAverageAccuracy(cards[0], 'all'), '73.85%')
  assert.equal(jiufenHotlist.catalogAverageAccuracy(cards[1], 'all'), '')
  assert.equal(jiufenHotlist.catalogAverageAccuracy({ ...cards[0], averageAccuracy: 0 }, 'all'), '0%')
  assert.equal(jiufenHotlist.catalogAverageAccuracy({ ...cards[0], averageAccuracy: 1.1 }, 'all'), '')
})

test('only a live verified binding hides duplicates from the normal library', () => {
  const title = 'The dingo debate'
  const canonical = { ...assets[1], id: 'p2-low-140', title }
  const duplicate = { ...canonical, id: 'p2-low-051' }
  const remote = jiufenCard('2017137445936140291', title, 'P2', { albums: [] })
  const local = [canonical, duplicate]
  assert.deepEqual(jiufenReading.combineJiufenReading(local, []), local)
  const matches = jiufenReading.combineJiufenReading(local, [remote])
  assert.deepEqual(matches.map(card => card.id), [canonical.id])
  assert.equal(matches[0].jiufenUnitId, remote.unitId)
  assert.deepEqual(jiufenReading.combineJiufenReading([duplicate], [remote]).map(card => card.id),
    [duplicate.id, remote.id])
})

test('a standalone hotlist stays online despite sharing a local title', () => {
  const remote = jiufenCard('animal', 'Animal intelligence', 'P1', {
    albums: [], hotlist: [{ part: 'P1', rank: 1, averageAccuracy: 0.69 }]
  })
  const [local, card] = jiufenReading.combineJiufenReading([assets[0]], [remote])
  assert.equal(local.hotlist, undefined)
  assert.equal(card.id, remote.id)
  assert.equal(card.zjia, false)
  assert.equal(jiufenHotlist.catalogAverageAccuracy(card, 'all'), '69%')
})

test('hotlist ordering uses the upstream rank inside each Part', () => {
  const local = assets[0]
  const ranked = [
    { ...local, hotlist: [{ part: 'P1', rank: 5 }] },
    { ...assets[1], hotlist: [{ part: 'P2', rank: 1 }] },
    jiufenCard('a', 'Zebra', 'P1', { hotlist: [{ part: 'P1', rank: 2 }] }),
    assets[2]
  ]
  assert.deepEqual(browseFilters.filterReadingAssets(ranked, { hotlistOnly: true }).map(card => card.id),
    ['jiufen:reading:a', 'judgement-1', 'completion-1'])
  assert.deepEqual(browseFilters.filterReadingAssets(ranked, { sortMode: 'hotlist-rank' }).map(card => card.id),
    ['jiufen:reading:a', 'judgement-1', 'completion-1', 'mixed-1'])
})

const ranked = (part, rank, title, extras = {}) => jiufenCard(`${part}-${rank}`, title, part, {
  hotlist: [{ albumId: 'hot', part, rank }], ...extras
})

test('the trending view keeps source order across every sort mode, Part and search', async t => {
  const remote = [
    ranked('P2', 1, 'Trend alpha', { frequency: 'high' }),
    ranked('P1', 3, 'Trend beta', { frequency: 'high' }),
    ranked('P1', 1, 'Trend zulu', { frequency: 'low' })
  ]
  const state = await browseState(t, { remote, query: { view: 'browse' } })
  state.hotlistOnly.value = true
  const source = ['jiufen:reading:P1-1', 'jiufen:reading:P1-3', 'jiufen:reading:P2-1']
  for (const mode of ['default', 'hotlist-rank', 'frequency-desc', 'difficulty-desc']) {
    state.sortMode.value = mode
    assert.deepEqual(ids(state), source, mode)
  }
  state.keyword.value = 'Trend'
  assert.deepEqual(ids(state), source)
  state.selectedCategory.value = 'P1'
  assert.deepEqual(ids(state), source.slice(0, 2))
  assert.equal(state.hotlistSkipped.value, true, 'P1 rank 2 is missing')
  state.selectedCategory.value = 'P2'
  assert.equal(state.hotlistSkipped.value, false)
})

test('turning the trending view off returns to the selected sort', async t => {
  const remote = [ranked('P1', 1, 'Zulu', { frequency: 'low' }), ranked('P2', 1, 'Alpha', { frequency: 'high' })]
  const state = await browseState(t, { remote, query: { view: 'browse' } })
  state.sourceFilter.value = 'jiufen'
  assert.deepEqual(ids(state), ['jiufen:reading:P1-1', 'jiufen:reading:P2-1'])
  state.sortMode.value = 'frequency-desc'
  assert.deepEqual(ids(state), ['jiufen:reading:P2-1', 'jiufen:reading:P1-1'])
  state.hotlistOnly.value = true
  assert.deepEqual(ids(state), ['jiufen:reading:P1-1', 'jiufen:reading:P2-1'])
  state.hotlistOnly.value = false
  assert.deepEqual(ids(state), ['jiufen:reading:P2-1', 'jiufen:reading:P1-1'])
})

test('a merged built-in card keeps the source rank among online cards', () => {
  const online = ranked('P1', 1, 'Unmatched article')
  const matched = jiufenCard('2017137445860642818', 'Online', 'P1', { hotlist: [{ part: 'P1', rank: 2 }] })
  const local = { ...assets[0], id: 'p1-medium-63' }
  const cards = jiufenReading.combineJiufenReading([local], [matched, online])
  assert.deepEqual(browseFilters.filterReadingAssets(cards, { hotlistOnly: true }).map(card => card.id),
    [online.id, local.id])
})

test('the shared comparator ranks P4 and keeps unranked cards last', () => {
  const cards = [{ id: 'none' }, ranked('P4', 2, 'b'), ranked('P4', 1, 'a'), ranked('P3', 5, 'c')]
  const order = part => [...cards].sort(jiufenHotlist.hotlistComparator(cards, part)).map(card => card.id)
  assert.deepEqual(order('all'), ['jiufen:reading:P3-5', 'jiufen:reading:P4-1', 'jiufen:reading:P4-2', 'none'])
  assert.deepEqual(order('P4').slice(0, 2), ['jiufen:reading:P4-1', 'jiufen:reading:P4-2'])
})

test('the skipped-entry notice needs a source that shows ranked cards', async t => {
  const state = await browseState(t, { remote: [ranked('P1', 2, 'Online only')], query: { view: 'browse' } })
  state.hotlistOnly.value = true
  for (const [source, skipped] of [['all', true], ['jiufen', true], ['zjia-reading', true], ['local', false], ['idictation', false]]) {
    state.sourceFilter.value = source
    assert.equal(state.hotlistSkipped.value, skipped, source)
  }
  state.sourceFilter.value = 'all'
  state.keyword.value = 'missing'
  state.frequencyFilter.value = 'low'
  assert.equal(state.hotlistSkipped.value, true, 'other filters do not decide the notice')

  // A ranked card merged into the built-in library is shown by the local source too.
  const merged = await browseState(t, {
    local: [{ ...assets[0], id: 'p1-medium-63' }],
    remote: [jiufenCard('2017137445860642818', 'Online', 'P1', { hotlist: [{ part: 'P1', rank: 2 }] })],
    query: { view: 'browse' }
  })
  merged.hotlistOnly.value = true
  merged.sourceFilter.value = 'local'
  assert.equal(merged.hotlistSkipped.value, true)
  merged.selectedCategory.value = 'P2'
  assert.equal(merged.hotlistSkipped.value, false)
})
