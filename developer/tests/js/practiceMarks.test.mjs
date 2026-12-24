// Highlights and flags belong to an attempt, whatever the source of the paper.
import assert from 'node:assert/strict'
import { test } from 'node:test'
import { readFileSync } from 'node:fs'
import { createRequire } from 'node:module'
import { useDraftSaveQueue } from '../../../apps/writing-vue/src/modules/reading-unified/composables/useDraftSaveQueue.js'

const appRequire = createRequire(new URL('../../../apps/writing-vue/package.json', import.meta.url))
const ts = appRequire('typescript')
const Vue = appRequire('vue')
const readRepo = path => readFileSync(new URL(`../../../${path}`, import.meta.url), 'utf8').replace(/\r\n/g, '\n')
const readApp = path => readRepo(`apps/writing-vue/src/${path}`)

function load(path, imports) {
  const module = { exports: {} }
  const code = ts.transpileModule(readApp(path), {
    compilerOptions: { module: ts.ModuleKind.CommonJS, target: ts.ScriptTarget.ES2022 }
  }).outputText
  new Function('require', 'module', 'exports', code)(id => imports[id] || {}, module, module.exports)
  return module.exports
}

const highlightCore = await import(
  new URL('../../../apps/writing-vue/src/modules/practice-reading/readingHighlightCore.js', import.meta.url).href
)

// A passage with one marked word, just enough DOM for the highlight composable to read it back.
function fakePassage() {
  const mark = {
    textContent: 'mining', dataset: { hlType: 'highlight' },
    closest: selector => selector === '.hl' ? mark : null,
    getAttribute: () => null
  }
  const node = { nodeType: 3, nodeValue: 'mining', data: 'mining', textContent: 'mining', length: 6, parentElement: mark }
  const root = { querySelectorAll: () => [] }
  globalThis.Node = { TEXT_NODE: 3 }
  globalThis.NodeFilter = { SHOW_TEXT: 4, FILTER_ACCEPT: 1, FILTER_REJECT: 2 }
  globalThis.document = {
    getElementById: id => id === 'left' ? root : null,
    createTreeWalker: () => { let read = false; return { nextNode: () => read ? null : (read = true, node) } }
  }
  return mark
}

function highlightsIn(options) {
  const saved = []
  const { useReadingHighlights } = load('modules/practice-reading/useReadingHighlights.ts', {
    vue: Vue,
    '../../i18n/index.js': { t: key => key },
    '@/api/enrichment-repository.js': {
      upsertAnnotation: async annotation => { saved.push(annotation); return { annotation: { id: annotation.id } } }
    },
    '@/api/reading-repository.js': { newKey: prefix => `${prefix}-1` },
    '@/api/tauri-bridge.js': { isTauriRuntime: () => true },
    './readingHighlightCore.js': highlightCore,
    '@/utils/lan-mode.js': { isLanMode: () => false },
    './readingQuestionIds': { normalizeQuestionId: value => String(value || '') }
  })
  const state = useReadingHighlights({
    assetIdSource: () => 'P1', getAttemptId: () => 'submitted-attempt',
    dictionaryLookupEnabled: () => false, ...options
  })
  return { state, saved }
}

test('a highlight drawn while reviewing a submitted attempt is saved to that attempt', async () => {
  const mark = fakePassage()
  const { state, saved } = highlightsIn({ reviewModeSource: () => true, persistsMarks: () => true })
  state.snapshotHighlights(new Set([mark]))
  assert.equal(await state.flushHighlightWrites(), true)
  assert.deepEqual(saved.map(row => [row.attemptId, row.anchor.text]), [['submitted-attempt', 'mining']])
})

test('the attempt row is stored before its first annotation, even when the id already exists', async () => {
  const mark = fakePassage()
  const stored = []
  const replies = [false, true]
  const { state, saved } = highlightsIn({
    getAttemptId: () => 'listening-s-p1',
    onAttemptEnsured: async () => {
      stored.push(saved.length)
      return replies.shift() ?? true
    }
  })
  state.snapshotHighlights(new Set([mark]))
  // The first draft save fails; flushing retries it before writing the mark.
  assert.equal(await state.flushHighlightWrites(), true)
  assert.deepEqual(stored, [0, 0])
  assert.deepEqual(saved.map(row => row.attemptId), ['listening-s-p1'])
})

test('a stored draft lets highlights persist offline without saving the answers again', async () => {
  let uploads = 0
  const queue = useDraftSaveQueue(async () => {
    uploads++
    if (uploads > 1) throw new Error('offline')
  })
  assert.equal(await queue.save(), true)
  for (const restored of [false, true]) {
    if (restored) {
      queue.reset()
      queue.markStored()
    }
    const mark = fakePassage()
    const { state, saved } = highlightsIn({ getAttemptId: () => 'draft', onAttemptEnsured: queue.ensureStored })
    state.snapshotHighlights(new Set([mark]))
    assert.equal(await state.flushHighlightWrites(), true)
    assert.equal(saved[0].attemptId, 'draft')
    assert.equal(uploads, 1)
  }
  queue.reset()
  assert.equal(await queue.ensureStored(), false, 'a new attempt needs its own parent row')
})

test('review pages that do not opt in still write nothing', async () => {
  const mark = fakePassage()
  const { state, saved } = highlightsIn({ reviewModeSource: () => true })
  state.snapshotHighlights(new Set([mark]))
  await state.flushHighlightWrites()
  assert.equal(saved.length, 0)
})

test('the reading page persists review marks under the reviewed attempt', () => {
  const page = readApp('views/PracticeReadingPage.vue')
  assert.match(page, /persistsMarks: \(\) => canAnnotate\.value && !materialMode\.value && !vocabularySourceMode\.value,/)
  assert.match(page, /getAttemptId: \(\) => reviewSubmission\.value\?\.attemptId \|\| \(isMemorizeMode\.value \? activeMemorizeAttemptId\.value : tauriAttemptId\)/)
  assert.match(page, /if \(canWriteDraft\(\)\) return draftQueue\.ensureStored\(\)/)
})

test('a listening preview saves and restores its draft but still cannot be submitted', async () => {
  const calls = []
  const repository = load('api/listening-repository.js', {
    '../i18n/index.js': { t: key => key },
    '@/api/jiufen.js': { isJiufenAsset: () => false },
    '@/api/idictation.js': { isIdictationListeningPreview: id => id.startsWith('idictation-listening-preview-') },
    '@/api/tauri-bridge.js': { invokeData: async command => { calls.push(command); return { id: 'draft' } } }
  })
  const assetId = 'idictation-listening-preview-a'
  await repository.saveListeningDraft({ attemptId: 'draft', assetId })
  assert.equal((await repository.getOpenListeningDraft(assetId)).attempt.id, 'draft')
  await assert.rejects(repository.submitListeningAttempt({ attemptId: 'draft', assetId }))
  assert.deepEqual(calls, ['listening_save_draft', 'listening_get_open_draft'])
  const commands = readRepo('src-tauri/src/commands/listening.rs')
  const save = commands.slice(commands.indexOf('pub fn listening_save_draft'), commands.indexOf('pub fn listening_get_open_draft'))
  assert.doesNotMatch(save, /PREVIEW_PREFIX/)
})

test('listening review points at question highlights and opens the marked part', async () => {
  const page = readApp('views/ListeningExamPage.vue')
  const start = page.indexOf('const markedSections = ref([])')
  const block = page.slice(start, page.indexOf('// Each part replaces the question DOM.', start))
  assert.ok(start > 0 && block)
  const opened = []
  const state = {
    ref: Vue.ref, watch: Vue.watch, reviewMode: Vue.ref(true), attemptId: Vue.ref('a1'),
    props: { assetId: 'L1' }, isTauriRuntime: () => true, activeSection: Vue.ref(1),
    setReviewView: view => opened.push(view), selectSection: async section => opened.push(section),
    listAnnotations: async () => ({ items: [
      { attemptId: 'a1', kind: 'highlight', scope: 'listening-3' },
      { attemptId: null, kind: 'note', scope: 'listening-2' },
      { attemptId: 'a1', kind: 'note', scope: 'passage' }
    ] })
  }
  const hint = new Function(...Object.keys(state), `${block}; return { markedSections, openMarkedQuestions }`)(...Object.values(state))
  await new Promise(resolve => setImmediate(resolve))
  assert.deepEqual(hint.markedSections.value, [3])
  await hint.openMarkedQuestions()
  assert.deepEqual(opened, ['questions', 3])
  assert.match(page, /const reviewView = ref\('answers'\)/)
})
