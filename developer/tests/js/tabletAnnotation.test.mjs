// Marking by swipe on the tablet: the decisions, and that the desktop gets none of it.
import assert from 'node:assert/strict'
import { test } from 'node:test'
import { readFileSync } from 'node:fs'
import { createRequire } from 'node:module'
import {
  HOLD_MS, gestureDecision, nearSideEdge, placeSelectionBar, wordEnd, wordStart
} from '../../../apps/writing-vue/src/modules/practice-reading/swipeSelectionCore.js'

const appRequire = createRequire(new URL('../../../apps/writing-vue/package.json', import.meta.url))
const ts = appRequire('typescript')
const Vue = appRequire('vue')

test('a sideways swipe selects, anything else scrolls, a long rest is the system\'s', () => {
  assert.equal(gestureDecision(6, 4, 50), 'pending')
  assert.equal(gestureDecision(20, 5, 50), 'select')
  assert.equal(gestureDecision(-20, 5, 50), 'select')
  assert.equal(gestureDecision(4, 30, 50), 'scroll')
  assert.equal(gestureDecision(20, 18, 50), 'scroll')
  assert.equal(gestureDecision(40, 0, HOLD_MS + 1), 'scroll')
})

test('starts at the screen sides belong to the back gesture', () => {
  assert.equal(nearSideEdge(10, 1180), true)
  assert.equal(nearSideEdge(1170, 1180), true)
  assert.equal(nearSideEdge(40, 1180), false)
})

test('a selection snaps to whole words, hyphens and apostrophes included', () => {
  const text = "The far-sighted ruler's edicts."
  const word = offset => text.slice(wordStart(text, offset), wordEnd(text, offset))
  assert.equal(word(6), 'far-sighted')
  assert.equal(word(11), 'far-sighted')
  assert.equal(word(18), "ruler's")
  // At either edge of a word it is still that word.
  assert.equal(word(3), 'The')
  assert.equal(word(4), 'far-sighted')
  // Trailing punctuation stays out, and a quote mark is not part of a word.
  assert.equal(text.slice(wordStart(text, 25), wordEnd(text, text.length)), 'edicts')
  assert.equal("'tea'".slice(wordStart("'tea'", 1), wordEnd("'tea'", 4)), 'tea')
})

test('the selection bar goes under the last line, else above, else along the bottom', () => {
  const view = { left: 0, top: 0, width: 1000, height: 800 }
  const line = (top, width = 100) => ({ top, bottom: top + 20, left: 100, width })
  assert.deepEqual(placeSelectionBar([line(100), line(120, 60)], view, 60, false), { top: 154, centerX: 130, isAbove: false })
  // A system selection keeps room for its handles below and its menu above.
  assert.equal(placeSelectionBar([line(100)], view, 60, true).top, 160)
  assert.deepEqual(placeSelectionBar([line(750)], view, 60, false), { top: 676, centerX: 150, isAbove: true })
  assert.equal(placeSelectionBar([line(750)], view, 60, true).top, 626)
  const tall = { top: 0, bottom: 800, left: 100, width: 100 }
  assert.deepEqual(placeSelectionBar([tall], view, 60, false), { top: 732, centerX: 150, isAbove: false })
  // Scrolled out of sight, or behind the keyboard.
  assert.equal(placeSelectionBar([line(900)], view, 60, false).top, 732)
})

// The composable with every import stubbed; returns what it asked the tablet and the document for.
function highlights(lan) {
  const source = readFileSync(new URL('../../../apps/writing-vue/src/modules/practice-reading/useReadingHighlights.ts', import.meta.url), 'utf8')
  const code = ts.transpileModule(source, { compilerOptions: { module: ts.ModuleKind.CommonJS, target: ts.ScriptTarget.ES2022 } }).outputText
  const built = []
  const listened = []
  const marking = []
  const imports = {
    vue: Vue,
    '@/utils/lan-mode.js': { isLanMode: () => lan },
    './useTabletAnnotation.js': {
      useTabletAnnotation: options => {
        built.push(options)
        return { setMarking: value => marking.push(value) }
      }
    }
  }
  const module = { exports: {} }
  new Function('require', 'module', 'exports', code)(id => imports[id] || {}, module, module.exports)
  globalThis.document = { addEventListener: type => listened.push(type), removeEventListener() {} }
  const state = module.exports.useReadingHighlights({})
  state.attachHighlightDocumentListeners()
  return { built, listened, marking }
}

test('outside LAN mode the tablet layer is never built and nothing extra is listened for', () => {
  const desktop = highlights(false)
  assert.equal(desktop.built.length, 0)
  assert.deepEqual(desktop.listened, ['selectionchange', 'click', 'contextmenu', 'keydown'])
  const tablet = highlights(true)
  assert.equal(tablet.built.length, 1)
  assert.deepEqual(tablet.marking, [true])
  delete globalThis.document
})
