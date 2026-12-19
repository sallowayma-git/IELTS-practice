import { applyUiLocale, t } from '../../../apps/writing-vue/src/i18n/index.js'
import assert from 'node:assert/strict'
import { test } from 'node:test'
import { readFileSync } from 'node:fs'
import { createRequire } from 'node:module'
import { useDraftSaveQueue } from '../../../apps/writing-vue/src/modules/reading-unified/composables/useDraftSaveQueue.js'

// The notes editor is a modal dialog. Its Tab trap must stay inside the dialog:
// the wrapper it sits in also holds the notes drawer, whose closed buttons are
// only slid off-screen (review finding on PR #264).

const appRequire = createRequire(new URL('../../../apps/writing-vue/package.json', import.meta.url))
const ts = appRequire('typescript')
// The Windows runner checks sources out with CRLF; markup assertions use LF.
const readApp = (path) => readFileSync(new URL(`../../../apps/writing-vue/src/${path}`, import.meta.url), 'utf8').replace(/\r\n/g, '\n')

const compiled = ts.transpileModule(readApp('modules/practice-reading/useReadingUiPreferences.ts'), {
  compilerOptions: { module: ts.ModuleKind.CommonJS, target: ts.ScriptTarget.ES2022 }
}).outputText

function load({ assetSource = () => ({ id: 'P1' }), ...annotationOps } = {}) {
  const vue = { ...appRequire('vue'), onBeforeUnmount: () => {} }
  const repository = {
    upsertAnnotation: async () => ({}), listAnnotations: async () => ({ items: [] }), deleteAnnotation: async () => ({}),
    ...annotationOps
  }
  const module = { exports: {} }
  new Function('require', 'module', 'exports', compiled)(
    (name) => {
      if (name === 'vue') return vue
      if (name.endsWith('/i18n/index.js')) return { t }
      if (name.endsWith('useTauriPreferences.js')) return { useTauriPreferences: () => ({ get: () => '', set: () => {} }) }
      if (name.endsWith('enrichment-repository.js')) return repository
      if (name.endsWith('useDraftSaveQueue.js')) return { useDraftSaveQueue }
      return appRequire(name)
    },
    module, module.exports
  )
  return module.exports.useReadingUiPreferences({ assetSource })
}

test('immediate close waits for the original note and appends two early quotes exactly once', async () => {
  let finishRead
  const saved = []
  const deleted = []
  const prefs = load({
    listAnnotations: () => new Promise(resolve => { finishRead = resolve }),
    upsertAnnotation: async cmd => { saved.push(cmd); return { annotation: { id: cmd.id } } },
    deleteAnnotation: async (...args) => { deleted.push(args) }
  })
  prefs.loadReadingNotes()
  assert.equal(prefs.notesReady.value, false)
  prefs.notesText.value = 'new text'
  prefs.notesText.value = ''
  prefs.appendReadingNoteQuote('first')
  prefs.appendReadingNoteQuote('second')
  assert.equal(prefs.notesPanelOpen.value, true)
  const flushing = prefs.flushReadingNotes()
  assert.deepEqual(saved, [])
  finishRead({ items: [{ id: 'saved-note', kind: 'note', noteText: '  old text  ' }] })
  assert.equal(await flushing, true)
  assert.equal(prefs.notesReady.value, true)
  const expected = '  old text  \n\n> first\n\n\n> second\n'
  assert.equal(prefs.notesText.value, expected)
  assert.deepEqual(saved.map(({ id, assetId, attemptId, noteText }) => [id, assetId, attemptId, noteText]),
    [['saved-note', 'P1', null, expected]])
  assert.deepEqual(deleted, [])
  const reopened = load({ listAnnotations: async () => ({ items: saved }) })
  await reopened.loadReadingNotes()
  assert.equal(reopened.notesText.value, expected)
})

test('a failed read keeps the original row untouched and quotes queued for retry', async () => {
  let fail = true
  const saved = []
  const deleted = []
  const prefs = load({
    listAnnotations: async () => {
      if (fail) throw new Error('read unavailable')
      return { items: [{ id: 'old', kind: 'note', noteText: 'keep me' }] }
    },
    upsertAnnotation: async cmd => { saved.push(cmd); return {} },
    deleteAnnotation: async (...args) => { deleted.push(args) }
  })
  prefs.loadReadingNotes()
  prefs.appendReadingNoteQuote('pending')
  assert.equal(await prefs.flushReadingNotes(), false)
  assert.equal(prefs.notesReady.value, false)
  assert.ok(prefs.notesError.value)
  prefs.notesText.value = 'unsafe'
  prefs.notesText.value = ''
  assert.deepEqual(saved, [])
  assert.deepEqual(deleted, [])
  fail = false
  await prefs.loadReadingNotes()
  assert.equal(await prefs.flushReadingNotes(), true)
  assert.equal(prefs.notesError.value, '')
  assert.deepEqual(saved.map(cmd => [cmd.id, cmd.noteText]), [['old', 'keep me\n\n> pending\n']])
})

test('a late read appends quotes only to the passage where they were selected', async () => {
  let asset = 'P1'
  let finishRead
  const saved = []
  const prefs = load({
    assetSource: () => ({ id: asset }),
    listAnnotations: id => id === 'P1'
      ? new Promise(resolve => { finishRead = resolve })
      : Promise.resolve({ items: [{ id: 'second', kind: 'note', noteText: 'second text' }] }),
    upsertAnnotation: async cmd => { saved.push(cmd); return {} }
  })
  prefs.loadReadingNotes()
  prefs.appendReadingNoteQuote('quoted in P1')
  const oldFlush = prefs.flushReadingNotes()
  prefs.clearReadingNotesDraft()
  asset = 'P2'
  await prefs.loadReadingNotes()
  finishRead({ items: [{ id: 'first', kind: 'note', noteText: 'first text' }] })
  assert.equal(await oldFlush, true)
  assert.equal(prefs.notesText.value, 'second text')
  assert.deepEqual(saved.map(cmd => [cmd.assetId, cmd.id, cmd.noteText]),
    [['P1', 'first', 'first text\n\n> quoted in P1\n']])
})

test('reading and listening both keep the editor read-only until hydration succeeds', () => {
  const editor = readApp('modules/reading-unified/components/UnifiedNotes.vue')
  assert.match(editor, /:readonly="!ready"/)
  assert.match(editor, /@input="ready && /)
  for (const file of ['PracticeReadingPage.vue', 'ListeningExamPage.vue']) {
    const page = readApp('views/' + file)
    assert.match(page, /:ready="notesReady"/)
    assert.match(page, /@retry-load="loadReadingNotes"/)
    assert.match(page, /useReadingHighlights\(\{[^]*?appendReadingNoteQuote/)
  }
})

test('a late save for another passage cannot replace the current annotation id', async () => {
  let asset = 'P1'
  let finishOldWrite
  let oldWriteStarted
  const started = new Promise(resolve => { oldWriteStarted = resolve })
  const saved = []
  const prefs = load({
    assetSource: () => ({ id: asset }),
    listAnnotations: async id => ({ items: [{ id: `${id}-note`, kind: 'note', noteText: `${id} text` }] }),
    upsertAnnotation: async cmd => {
      saved.push(cmd)
      if (cmd.assetId === 'P1') return new Promise(resolve => { finishOldWrite = resolve; oldWriteStarted() })
      return { annotation: { id: cmd.id } }
    }
  })
  await prefs.loadReadingNotes()
  prefs.notesText.value = 'last edit on P1'
  const oldFlush = prefs.flushReadingNotes()
  await started
  prefs.clearReadingNotesDraft()
  asset = 'P2'
  await prefs.loadReadingNotes()
  prefs.notesText.value = 'typed on P2'
  finishOldWrite({ annotation: { id: 'late-P1-id' } })
  assert.equal(await oldFlush, true)
  assert.equal(await prefs.flushReadingNotes(), true)
  assert.deepEqual(saved.map(({ id, assetId, noteText }) => [id, assetId, noteText]),
    [['P1-note', 'P1', 'last edit on P1'], ['P2-note', 'P2', 'typed on P2']])
})

test('a failed write blocks the flush and the same note can be retried and cleared', async () => {
  const writes = []
  const deleted = []
  const prefs = load({
    upsertAnnotation: async cmd => {
      writes.push(cmd)
      if (writes.length === 1) throw new Error('temporary write failure')
      return { annotation: { id: 'existing-note' } }
    },
    deleteAnnotation: async (...args) => { deleted.push(args) }
  })
  await prefs.loadReadingNotes()
  prefs.notesText.value = 'keep this edit'
  assert.equal(await prefs.flushReadingNotes(), false)
  assert.equal(prefs.notesText.value, 'keep this edit')
  assert.match(prefs.notesError.value, /笔记保存失败/)
  assert.equal(await prefs.flushReadingNotes(), true)
  prefs.notesText.value = ''
  assert.equal(await prefs.flushReadingNotes(), true)
  assert.deepEqual(writes.map(cmd => cmd.noteText), ['keep this edit', 'keep this edit'])
  assert.ok(writes[0].id)
  assert.equal(writes[0].id, writes[1].id)
  assert.deepEqual(deleted, [['existing-note', 'P1', null]])
})

// A button-ish element that records focus; `document.activeElement` follows it.
function element(name) {
  const el = { name, hidden: false, focus() { globalThis.document.activeElement = el } }
  return el
}

// notesPanel = a wrapper holding [drawer buttons..., a role=dialog editor].
function scene() {
  const drawer = [element('drawer-new'), element('drawer-close'), element('drawer-row')]
  const editor = [element('editor-close'), element('editor-body')]
  const dialog = { querySelectorAll: () => editor }
  const wrapper = {
    querySelector: (selector) => (selector === '[role="dialog"]' ? dialog : null),
    querySelectorAll: () => [...drawer, ...editor]
  }
  return { drawer, editor, wrapper }
}

function tab(prefs, { shift = false } = {}) {
  let prevented = false
  prefs.handleNotesDialogKeydown({ key: 'Tab', shiftKey: shift, preventDefault: () => { prevented = true }, stopPropagation() {} })
  return prevented
}

test('Tab cycles inside the editor dialog and never reaches the drawer buttons', () => {
  const prefs = load()
  const { editor, wrapper } = scene()
  globalThis.document = { activeElement: null, documentElement: {} }
  prefs.notesPanel.value = wrapper
  prefs.notesPanelOpen.value = true

  editor[1].focus()
  assert.ok(tab(prefs))
  assert.equal(document.activeElement.name, 'editor-close', 'from the last control it wraps to the first, inside the dialog')
  assert.ok(tab(prefs))
  assert.equal(document.activeElement.name, 'editor-body')
  assert.ok(tab(prefs, { shift: true }))
  assert.equal(document.activeElement.name, 'editor-close')
  assert.ok(tab(prefs, { shift: true }))
  assert.equal(document.activeElement.name, 'editor-body', 'Shift+Tab wraps backwards inside the dialog')
})

test('focus that is already in the drawer is pulled back into the dialog', () => {
  const prefs = load()
  const { drawer, wrapper } = scene()
  globalThis.document = { activeElement: null, documentElement: {} }
  prefs.notesPanel.value = wrapper
  prefs.notesPanelOpen.value = true

  drawer[2].focus()
  assert.ok(tab(prefs))
  assert.equal(document.activeElement.name, 'editor-close')
})

test('with the editor closed the trap does nothing', () => {
  const prefs = load()
  const { drawer, wrapper } = scene()
  globalThis.document = { activeElement: null, documentElement: {} }
  prefs.notesPanel.value = wrapper
  prefs.notesPanelOpen.value = false
  drawer[0].focus()
  assert.equal(tab(prefs), false)
  assert.equal(document.activeElement.name, 'drawer-new')
})

test('the closed drawer keeps its buttons out of the Tab order, the open drawer does not', () => {
  const source = readApp('modules/reading-unified/components/UnifiedNotes.vue')
  // One computed decides it, and every drawer button uses it.
  assert.match(source, /const drawerTabindex = computed\(\(\) => \(props\.drawerOpen \? undefined : -1\)\)/)
  for (const cls of ['reading-note-outline-add', `:aria-label="t('reading.close-note-list')"`, 'reading-note-open']) {
    const at = source.indexOf(cls)
    assert.ok(at > 0, cls)
    const tag = source.slice(source.lastIndexOf('<button', at), source.indexOf('>', at))
    assert.ok(tag.includes(':tabindex="drawerTabindex"'), `${cls} follows the drawer state`)
  }
  // The editor's own close button is not part of the drawer.
  const editorLabel = source.indexOf(":aria-label=\"t('reading.close-note')\"")
  assert.ok(editorLabel > 0)
  const editorClose = source.slice(source.lastIndexOf('<button', editorLabel), source.indexOf('>', editorLabel))
  assert.equal(t('reading.close-note'), '关闭笔记')
  assert.equal(t('reading.close-note-list'), '关闭笔记列表')
  try {
    applyUiLocale('en-US')
    assert.equal(t('reading.close-note'), 'Close note')
    assert.equal(t('reading.close-note-list'), 'Close note list')
  } finally {
    applyUiLocale('zh-CN')
  }
  assert.ok(!editorClose.includes('drawerTabindex'))
  // No inert/visibility/display: those would move the exam-freeze computed styles.
  const template = source.slice(0, source.indexOf('</template>'))
  assert.ok(!/[:\s]inert[\s=>]/.test(template) && !/:style="[^"]*(visibility|display)/.test(template.replace(/editorOpen \? editorStyle : \{ display: 'none' \}/, '')), 'the drawer is not inert / hidden by style')
})
