import assert from 'node:assert/strict'
import { test } from 'node:test'
import {
  COMPACT_WINDOW_MS,
  HISTORY_WINDOW_ROWS,
  STRUCTURED_ACTIONS,
  lastStructuredTurnFromRows,
  routeCoachTurn
} from '../../../apps/writing-vue/src/modules/practice-reading/coachTurnRouting.js'

// Routing is a pure function of the turn and the last structured turn: the
// composable only has to apply what it answers.

const NOW = Date.parse('2026-12-10T10:00:00Z')
const last = (overrides = {}) => ({ action: 'explain_selection', targetText: 'x', at: NOW - 60_000, completed: true, ...overrides })
const preset = (action) => ({ action, promptKind: 'preset', targetText: 'y' })
const CONTINUE = { isolated: false, compact: false }
const COMPACT = { isolated: false, compact: true }
const ISOLATED = { isolated: true, compact: false }

test('typed text, follow-up chips and re-asks continue the conversation', () => {
  for (const promptKind of ['freeform', 'followup', 'reask']) {
    assert.deepEqual(routeCoachTurn({ action: 'chat', promptKind, targetText: '' }, null, NOW), CONTINUE, promptKind)
    // Even right after a structured turn of the same action.
    assert.deepEqual(routeCoachTurn({ action: 'explain_selection', promptKind, targetText: '' }, last(), NOW), CONTINUE, promptKind)
  }
  assert.deepEqual(routeCoachTurn({ action: 'chat' }, null, NOW), CONTINUE, 'a missing kind is typed text')
})

test('the same structured action, completed, inside the window keeps history and goes compact', () => {
  for (const action of STRUCTURED_ACTIONS) {
    assert.deepEqual(routeCoachTurn(preset(action), last({ action }), NOW), COMPACT, action)
  }
})

test('a different structured action, or no previous one, is isolated', () => {
  assert.deepEqual(routeCoachTurn(preset('sentence_analysis'), last({ action: 'explain_selection' }), NOW), ISOLATED)
  assert.deepEqual(routeCoachTurn(preset('hint'), null, NOW), ISOLATED)
})

test('a previous turn that did not complete never makes the next one compact', () => {
  assert.deepEqual(routeCoachTurn(preset('explain_selection'), last({ completed: false }), NOW), ISOLATED)
})

test('the compact window expires after thirty minutes', () => {
  assert.equal(COMPACT_WINDOW_MS, 30 * 60 * 1000)
  assert.deepEqual(routeCoachTurn(preset('explain_selection'), last({ at: NOW - COMPACT_WINDOW_MS }), NOW), COMPACT)
  assert.deepEqual(routeCoachTurn(preset('explain_selection'), last({ at: NOW - COMPACT_WINDOW_MS - 1 }), NOW), ISOLATED)
  assert.deepEqual(routeCoachTurn(preset('explain_selection'), last({ at: NOW + 5_000 }), NOW), ISOLATED, 'a clock that ran backwards is not "recent"')
})

test('the automatic review and unknown actions keep today\'s isolation', () => {
  assert.deepEqual(routeCoachTurn(preset('review_set'), last({ action: 'review_set' }), NOW), ISOLATED)
  assert.deepEqual(routeCoachTurn(preset('mystery'), last({ action: 'mystery' }), NOW), ISOLATED)
})

test('the last structured turn is read back from stored rows', () => {
  const at = '2026-12-10T09:50:00Z'
  const rows = [
    { id: 'u1', role: 'user', content: 'a', createdAt: '2026-12-10T09:00:00Z', structuredPayload: { action: 'hint' } },
    { id: 'a1', role: 'assistant', status: 'completed', content: 'b' },
    { id: 'u2', role: 'user', content: 'c', createdAt: at, structuredPayload: { action: 'explain_selection', isolated: true } },
    { id: 'a2', role: 'assistant', status: 'completed', content: 'd' },
    { id: 'u3', role: 'user', content: 'typed', createdAt: '2026-12-10T09:55:00Z', structuredPayload: { action: 'chat', promptKind: 'freeform' } }
  ]
  assert.deepEqual(lastStructuredTurnFromRows(rows), { action: 'explain_selection', targetText: '', at: Date.parse(at), completed: true })
  assert.equal(lastStructuredTurnFromRows(rows.slice(0, 3)).completed, false, 'no answer after it yet')
  assert.equal(lastStructuredTurnFromRows([{ role: 'user', structuredPayload: { action: 'hint' } }]), null, 'unknown time')
  assert.equal(lastStructuredTurnFromRows([]), null)
  assert.equal(lastStructuredTurnFromRows(undefined), null)
})

test('a turn counts as completed only through the replies before the next user row', () => {
  const rows = [
    { id: 'u1', role: 'user', createdAt: '2026-12-10T09:00:00Z', structuredPayload: { action: 'hint' } },
    { id: 'u2', role: 'user', createdAt: '2026-12-10T09:01:00Z', structuredPayload: { action: 'explain_selection' } },
    { id: 'a2', role: 'assistant', status: 'completed', content: 'answers u2' }
  ]
  assert.equal(lastStructuredTurnFromRows(rows).completed, true)
  const failedThenNext = [
    { id: 'u1', role: 'user', createdAt: '2026-12-10T09:00:00Z', structuredPayload: { action: 'hint' } },
    { id: 'a1', role: 'assistant', status: 'failed', content: 'boom' },
    { id: 'u2', role: 'user', createdAt: '2026-12-10T09:01:00Z', structuredPayload: { action: 'chat' } },
    { id: 'a2', role: 'assistant', status: 'completed', content: 'answers u2 only' }
  ]
  assert.equal(lastStructuredTurnFromRows(failedThenNext).completed, false, 'a later user turn\'s answer is not this turn\'s')
})

test('a structured turn trimmed out of the history window is not eligible', () => {
  const structured = { id: 'u0', role: 'user', createdAt: '2026-12-10T09:00:00Z', structuredPayload: { action: 'hint' } }
  const filler = (count) => Array.from({ length: count }, (_, i) => ({ id: `f${i}`, role: i % 2 ? 'assistant' : 'user', status: 'completed', createdAt: '2026-12-10T09:30:00Z', structuredPayload: { action: 'chat' } }))
  assert.ok(lastStructuredTurnFromRows([structured, ...filler(HISTORY_WINDOW_ROWS - 1)]), 'oldest row still inside the window')
  assert.equal(lastStructuredTurnFromRows([structured, ...filler(HISTORY_WINDOW_ROWS)]), null, 'one row further and it is gone')
})
