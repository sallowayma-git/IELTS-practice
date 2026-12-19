import assert from 'node:assert/strict'
import { test } from 'node:test'
import { readFileSync } from 'node:fs'
import { createRequire } from 'node:module'
import { lanBlocksSource, lanSources } from '../../../apps/writing-vue/src/utils/lan-mode.js'
import * as browseFilters from '../../../apps/writing-vue/src/modules/practice-reading/browseFilters.js'
import * as jiufenReading from '../../../plug/jiufen/readingCatalog.js'
import { QUESTION_KIND_LABELS } from '../../../apps/writing-vue/src/modules/practice-reading/readingTags.js'
import { beginReadingLibraryQueue, supportsReadingLibraryProgress } from '../../../apps/writing-vue/src/modules/practice-reading/readingLibraryQueue.js'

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
    useReadingLibrary: () => ({ loadReadingAssets: async () => ({ data: assets }) }),
    beginReadingLibraryQueue, supportsReadingLibraryProgress,
    getPracticeLibraryProgress: async () => [],
    suiteWorkflow: { active: async () => [] },
    isTauriRuntime: () => true, listActiveEndless: async () => [],
    onlineReadingSuite: { list: async () => [] },
    formatTodayLabel: () => 'Today',
    usePracticeClock: () => ({ today: ref('2026-12-13') })
  }
  const state = scope.run(() => new Function(...Object.keys(deps), `${script}
    return { readingAssets, filteredReadingAssets, questionKind, questionKindLabel,
      selectedType, selectedCategory, frequencyFilter, hotlistOnly, keyword, sortMode,
      sourceFilter, clearQuestionKind, clearSearch, loadAssets, activeView, handleBrowsePrimaryAction };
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

test('a Z家 or hotlist match is one built-in card whose primary action opens the local asset', async t => {
  const remote = [jiufenCard('animal', 'ANIMAL Intelligence!', 'P1', {
    available: false,
    averageAccuracy: 0.7385,
    hotlist: [{ part: 'P1', rank: 2, averageAccuracy: 0.72 }]
  })]
  const state = await browseState(t, { remote, query: { view: 'browse' } })
  assert.deepEqual(ids(state), ['judgement-1', 'completion-1', 'mixed-1'])
  state.sourceFilter.value = 'zjia-reading'
  assert.deepEqual(ids(state), ['judgement-1'])
  state.hotlistOnly.value = true
  const card = state.filteredReadingAssets.value[0]
  assert.equal(card.jiufenUnitId, 'animal')
  assert.equal(card.verifiedJiufenUnitId, undefined)
  assert.equal(card.available, undefined, 'remote access does not disable the local resource')
  assert.equal(jiufenReading.readingAverageAccuracy(card, 'P1'), '72%')
  await state.handleBrowsePrimaryAction(card)
  assert.deepEqual(state.navigations, [{ name: 'PracticeReading', params: { assetId: 'judgement-1' }, query: {} }])
})

test('a collision, Part mismatch, imported copy, or multi-Part item never redirects automatically', () => {
  const { combineJiufenReading } = jiufenReading
  const remote = [jiufenCard('animal', 'Animal intelligence', 'P1')]
  const local = assets[0]
  const secondLocal = { ...local, id: 'judgement-2' }
  const imported = { ...local, sourceKind: 'imported' }
  const mismatched = { ...local, category: 'P2' }
  for (const [locals, online] of [
    [[local, secondLocal], remote],
    [[local], [remote[0], jiufenCard('animal-v2', 'Animal intelligence V2', 'P1')]],
    [[imported], remote],
    [[mismatched], remote],
    [[local], [{ ...remote[0], parts: ['P1', 'P2'] }]]
  ]) {
    assert.equal(combineJiufenReading(locals, online).length, locals.length + online.length)
  }
})

test('a verified unit ID selects its audited local version despite title ambiguity', () => {
  const title = 'A Brief History of Humans and Food'
  const local = [{ ...assets[0], id: 'p1-medium-63', title }, { ...assets[0], id: 'different-version', title }]
  const remote = [jiufenCard('2017137445860642818', title, 'P1', { averageAccuracy: 0.7385 })]
  const cards = jiufenReading.combineJiufenReading(local, remote)
  assert.deepEqual(cards.map(card => card.id), ['p1-medium-63', 'different-version'])
  assert.equal(cards[0].verifiedJiufenUnitId, '2017137445860642818')
  assert.equal(jiufenReading.readingAverageAccuracy(cards[0], 'all'), '73.85%')
  assert.equal(jiufenReading.readingAverageAccuracy(cards[1], 'all'), '')
  assert.equal(jiufenReading.readingAverageAccuracy({ ...cards[0], averageAccuracy: 0 }, 'all'), '0%')
  assert.equal(jiufenReading.readingAverageAccuracy({ ...cards[0], averageAccuracy: 1.1 }, 'all'), '')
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

test('a standalone hotlist can match a local title independently of Z家 membership', () => {
  const remote = jiufenCard('animal', 'Animal intelligence', 'P1', {
    albums: [], hotlist: [{ part: 'P1', rank: 1, averageAccuracy: 0.69 }]
  })
  const [card] = jiufenReading.combineJiufenReading([assets[0]], [remote])
  assert.equal(card.id, 'judgement-1')
  assert.equal(card.zjia, false)
  assert.equal(jiufenReading.readingAverageAccuracy(card, 'all'), '69%')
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
