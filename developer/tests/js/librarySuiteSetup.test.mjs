import assert from 'node:assert/strict'
import { test } from 'node:test'
import { t as translate } from '../../../apps/writing-vue/src/i18n/index.js'
import { useSuiteSetup } from '../../../apps/writing-vue/src/modules/practice-library/useSuiteSetup.js'
import { WRITING_SUITE_PARTS, createWritingSimulationStart, writingSuitePart } from '../../../apps/writing-vue/src/modules/practice-library/writingSuite.js'

function mockTopics(t, rows) {
  const calls = []
  const previous = globalThis.window
  globalThis.window = { __TAURI_INTERNALS__: { invoke: async (command, args) => {
    calls.push([command, args])
    if (command === 'writing_simulation_start') return { id: 'simulation-1' }
    const matches = rows.filter(row => row.taskType === args.query.taskType)
    return { items: matches.slice(args.query.offset, args.query.offset + args.query.limit), total: matches.length }
  } } }
  t.after(() => {
    if (previous === undefined) delete globalThis.window
    else globalThis.window = previous
  })
  return () => calls.filter(([command]) => command === 'writing_simulation_start').map(([, args]) => args.cmd)
}

function writingSetup(sessions = []) {
  const start = createWritingSimulationStart()
  return useSuiteSetup({
    parts: WRITING_SUITE_PARTS, partOf: writingSuitePart,
    start: async ({ picks }) => sessions.push(await start(picks))
  })
}

const rows = [{ id: 't1', taskType: 'task1' }, { id: 't2', taskType: 'task2' }]

test('a random writing set draws one topic per task and starts the simulation', async t => {
  const starts = mockTopics(t, rows)
  const sessions = []
  const suite = writingSetup(sessions)
  suite.openSelector()
  await suite.submit()
  assert.equal(suite.error.value, '')
  assert.equal(suite.open.value, false)
  assert.deepEqual(starts().map(cmd => [cmd.task1TopicId, cmd.task2TopicId]), [['t1', 't2']])
  assert.equal(sessions.length, 1)
})

test('a task without topics keeps the dialog open with a reason', async t => {
  const starts = mockTopics(t, rows.slice(0, 1))
  const suite = writingSetup()
  suite.openSelector()
  await suite.submit()
  assert.equal(suite.error.value, translate('writing.suite-no-topics', { p0: 'Task 2' }))
  assert.equal(suite.open.value, true)
  assert.equal(starts().length, 0)
})

test('a picked writing set replaces per task and retries one pair with one request id', async t => {
  const starts = mockTopics(t, rows)
  const suite = writingSetup()
  suite.openSelector()
  suite.method.value = 'custom'
  suite.submit()
  suite.pick({ id: 'old', type: 'task1' })
  assert.equal(suite.pickLabel({ id: 'a', type: 'task1' }), translate('reading.replace', { p0: 'Task 1' }))
  suite.pick({ id: 'a', type: 'task1' })
  assert.equal(suite.pickLabel({ id: 'a', type: 'task1' }), translate('reading.selected'))
  assert.equal(suite.ready.value, false)
  suite.pick({ id: 'b', type: 'task2' })
  await suite.confirm()
  assert.equal(suite.draft.value, null)
  suite.submit()
  suite.pick({ id: 'a', type: 'task1' })
  suite.pick({ id: 'b', type: 'task2' })
  await suite.confirm()
  assert.equal(starts().length, 2)
  assert.equal(starts()[0].requestId, starts()[1].requestId)
})

test('a blocked set never starts and never enters picking', () => {
  let started = 0
  const suite = useSuiteSetup({ parts: ['P1'], partOf: card => card.part, blocker: () => 'blocked', start: () => { started += 1 } })
  suite.openSelector()
  suite.submit()
  suite.method.value = 'custom'
  suite.submit()
  assert.equal(started, 0)
  assert.equal(suite.draft.value, null)
  assert.equal(suite.open.value, true)
})
