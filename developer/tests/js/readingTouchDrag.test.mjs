// Tablet drag: what a press means, that a finger drop answers exactly like a
// mouse drop, and that nothing is attached outside LAN mode.
import assert from 'node:assert/strict'
import { test } from 'node:test'
import { readFileSync } from 'node:fs'
import { createRequire } from 'node:module'
import { createPressGesture, HOLD_MS } from '../../../apps/writing-vue/src/modules/practice-reading/touchDragGesture.js'
import { useTouchDrag } from '../../../apps/writing-vue/src/modules/practice-reading/useTouchDrag.js'

const press = () => createPressGesture(1, 100, 100, 0)

test('a tap, still or slightly shaky, stays a tap', () => {
  assert.equal(press().release(), 'tap')
  const shaky = press()
  assert.equal(shaky.move(103, 102, 40), 'wait')
  assert.equal(shaky.release(), 'tap')
})

test('mainly sideways movement picks the option up at once', () => {
  const gesture = press()
  assert.equal(gesture.move(108, 103, 20), 'start')
  assert.equal(gesture.blocksScroll(20), true)
  assert.equal(gesture.move(300, 260, 40), 'drag')
  assert.equal(gesture.release(), 'drop')
})

test('after a hold any further movement picks it up, even straight down', () => {
  const gesture = press()
  assert.equal(gesture.blocksScroll(HOLD_MS - 1), false)
  assert.equal(gesture.blocksScroll(HOLD_MS), true)
  assert.equal(gesture.move(100, 108, HOLD_MS + 10), 'start')
  assert.equal(gesture.move(100, 180, HOLD_MS + 30), 'drag')
  assert.equal(gesture.release(), 'drop')
})

test('a quick vertical swipe is left to the pane', () => {
  const gesture = press()
  assert.equal(gesture.move(102, 80, 30), 'scroll')
  assert.equal(gesture.blocksScroll(HOLD_MS * 2), false)
  assert.equal(gesture.move(200, 80, 60), 'ignore')
  assert.equal(gesture.release(), 'ignore')
})

test('a finger that drifted early is not holding', () => {
  const gesture = press()
  assert.equal(gesture.move(101, 106, 60), 'wait')
  assert.equal(gesture.blocksScroll(HOLD_MS * 2), false)
  assert.equal(gesture.move(101, 130, HOLD_MS * 2), 'scroll')
})

test('a drag that never left the spot drops nothing', () => {
  const gesture = press()
  gesture.move(108, 100, 20)
  assert.equal(gesture.release(), 'tap')
})

test('a cancelled press (pointercancel, second finger, Escape) does nothing more', () => {
  const gesture = press()
  gesture.move(130, 100, 20)
  gesture.cancel()
  assert.equal(gesture.blocksScroll(40), false)
  assert.equal(gesture.move(200, 100, 40), 'ignore')
  assert.equal(gesture.release(), 'ignore')
})

test('outside LAN mode nothing is attached', () => {
  const drag = useTouchDrag({ root: null, drag: {}, resetOn: [] })
  assert.deepEqual(drag, { enabled: false, listeners: {} })
})

const appRequire = createRequire(new URL('../../../apps/writing-vue/package.json', import.meta.url))
const ts = appRequire('typescript')

function loadPracticeModule(name, imports = {}) {
  const source = readFileSync(new URL(`../../../apps/writing-vue/src/modules/practice-reading/${name}.ts`, import.meta.url), 'utf8')
  const module = { exports: {} }
  const compiled = ts.transpileModule(source,
    { compilerOptions: { module: ts.ModuleKind.CommonJS, target: ts.ScriptTarget.ES2022 } }).outputText
  new Function('require', 'module', 'exports', compiled)(id => imports[id] || appRequire(id), module, module.exports)
  return module.exports
}

const selection = await import('../../../apps/writing-vue/src/modules/practice-reading/readingDragSelectionCore.js')
const { useReadingInteractions } = loadPracticeModule('useReadingInteractions', {
  '../../i18n/index.js': { t: (key) => key },
  './readingQuestionIds': loadPracticeModule('readingQuestionIds'),
  './readingDragSelectionCore.js': selection
})

function element(kind, dataset = {}) {
  const node = {
    dataset,
    classList: { remove() {} },
    closest: (selectors) => (selectors.includes(kind) ? node : null)
  }
  return node
}

function board(readOnly = false) {
  const answers = { q1: '', q2: 'B', q9: '' }
  const interactions = useReadingInteractions({
    payloadSource: {
      interactionModel: Object.fromEntries(Object.keys(answers).map(id => [id, { control: 'dragdrop' }])),
      questionGroups: [{ groupId: 'g1', questionIds: ['q1', 'q2'] }, { groupId: 'g2', questionIds: ['q9'] }]
    },
    readOnlyModeSource: () => readOnly,
    getAnswerValue: (id) => answers[id],
    getRawAnswer: (id) => answers[id],
    assignAnswer: (id, value) => { answers[id] = value }
  })
  return { answers, interactions }
}

const zone = (id) => element('.match-dropzone', { question: id })
const pool = () => element('.options-pool')
const fromPool = (value) => ({ value, label: value, sourceQuestionId: '', groupId: 'g1' })
const fromZone = (id, value) => ({ value, label: value, sourceQuestionId: id, groupId: 'g1' })

const DROPS = [
  ['place', fromPool('A'), () => zone('q1')],
  ['used option', fromPool('B'), () => zone('q1')],
  ['move between gaps', fromZone('q2', 'B'), () => zone('q1')],
  ['return to the pool', fromZone('q2', 'B'), pool],
  ['pool option on the pool', fromPool('A'), pool],
  ['another group', fromPool('A'), () => zone('q9')],
  ['outside', fromPool('A'), () => element('.nowhere')]
]

test('mouse and touch drops give the same answers', () => {
  for (const readOnly of [false, true]) {
    for (const [name, payload, target] of DROPS) {
      const mouse = board(readOnly)
      const touch = board(readOnly)
      mouse.interactions.handleDrop({ target: target(), preventDefault() {},
        dataTransfer: { getData: () => JSON.stringify(payload) } })
      touch.interactions.dropDragPayload(payload, target())
      assert.deepEqual(touch.answers, mouse.answers, `${name}, readOnly ${readOnly}`)
    }
  }
})

test('drop results', () => {
  const after = (index) => {
    const { answers, interactions } = board()
    interactions.dropDragPayload(DROPS[index][1], DROPS[index][2]())
    return [answers.q1, answers.q2, answers.q9]
  }
  assert.deepEqual(DROPS.map((_, index) => after(index)), [
    ['A', 'B', ''], ['', 'B', ''], ['B', '', ''], ['', '', ''], ['', 'B', ''], ['', 'B', ''], ['', 'B', '']
  ])
})
