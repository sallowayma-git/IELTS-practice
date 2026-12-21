import assert from 'node:assert/strict'
import { test } from 'node:test'
import { readFileSync } from 'node:fs'
import { resolveMemoryEvidence, memoryEvidenceRoute } from '../../../apps/writing-vue/src/utils/format.js'

const observation = {
  id: 'obs-1', userId: 'local', observationType: 'question_outcome',
  observedAt: '2026-10-01', scopeKey: 'reading.tfng', valueText: '判断题改答后仍错误',
  evidence: [{ eventId: 'ev-1', evidenceRole: 'support', ordinal: 0 }]
}
const event = {
  id: 'ev-1', userId: 'local', activity: 'reading', assetId: 'asset-1',
  attemptId: 'attempt-1', questionId: 'q-1', eventType: 'reading_question_outcome',
  sourceKind: 'attempt', sourceId: 'attempt-1', occurredAt: '2026-10-01',
  payload: { isCorrect: false, changeCount: 2 }
}
function readers(observations = [observation], events = [event]) {
  return {
    observations: async () => ({ observations, missingIds: [], freshness: 'fresh' }),
    events: async () => ({ events, missingIds: [] })
  }
}

test('exact memory -> observation -> event -> attempt chain preserves original and source', async () => {
  const result = await resolveMemoryEvidence(['obs-1'], readers())
  assert.equal(result.items[0].original, observation.valueText)
  assert.match(result.items[0].events[0].original, /"changeCount": 2/)
  assert.match(result.items[0].events[0].source, /support.*attempt-1/)
  assert.match(result.items[0].events[0].location, /q-1/)
  assert.deepEqual(result.items[0].events[0].route, {
    name: 'PracticeReadingReview', params: { assetId: 'asset-1', sessionId: 'attempt-1' }
  })
})

test('unrequested observations and unlinked events never become evidence', async () => {
  const result = await resolveMemoryEvidence(['obs-1'], readers(
    [observation, { ...observation, id: 'unrelated', evidence: [{ eventId: 'bad' }] }],
    [event, { ...event, id: 'bad' }]
  ))
  assert.equal(result.items.length, 1)
  assert.equal(result.items[0].events.length, 1)
  assert.match(result.items[0].events[0].id, /^ev-1:/)
})

test('foreign-user observations/events are not shown; missing chains are disclosed', async () => {
  const result = await resolveMemoryEvidence(['obs-1', 'foreign'], readers(
    [observation, { ...observation, id: 'foreign', userId: 'other' }], [{ ...event, userId: 'other' }]
  ))
  assert.equal(result.items.length, 1)
  assert.equal(result.items[0].events.length, 0)
  assert.equal(result.warnings.length, 2)
})

test('reads are bounded and deduplicated with explicit truncation', async () => {
  const ids = Array.from({ length: 25 }, (_, i) => `obs-${i}`)
  let requestedObservations, requestedEvents
  const result = await resolveMemoryEvidence([...ids, ...ids], {
    observations: async (requested) => {
      requestedObservations = requested
      return { observations: requested.map((id) => ({ ...observation, id,
        evidence: Array.from({ length: 60 }, (_, i) => ({ eventId: `ev-${i}`, ordinal: i, evidenceRole: 'support' }))
      })), missingIds: [] }
    },
    events: async (requested) => {
      requestedEvents = requested
      return { events: [], missingIds: requested }
    }
  })
  assert.equal(requestedObservations.length, 20)
  assert.equal(requestedEvents.length, 50)
  assert.equal(result.truncated, true)
  assert.ok(result.warnings.some((text) => text.includes('不是全部证据')))
})

test('successful unlinked memory is empty without making a host request', async () => {
  const fail = async () => { throw new Error('must not call') }
  assert.deepEqual(await resolveMemoryEvidence([], { observations: fail, events: fail }), {
    items: [], warnings: [], truncated: false
  })
})

test('missing observation is an incomplete chain, not healthy empty evidence', async () => {
  const result = await resolveMemoryEvidence(['missing'], readers([], []))
  assert.equal(result.items.length, 0)
  assert.match(result.warnings[0], /无法核验/)
})

test('observation/event read failures and malformed responses reject instead of reporting empty', async () => {
  await assert.rejects(resolveMemoryEvidence(['obs-1'], { ...readers(), observations: async () => { throw new Error('offline') } }), /offline/)
  await assert.rejects(resolveMemoryEvidence(['obs-1'], { ...readers(), events: async () => { throw new Error('event offline') } }), /event offline/)
  await assert.rejects(resolveMemoryEvidence(['obs-1'], { ...readers(), observations: async () => null }), /响应无效/)
  await assert.rejects(resolveMemoryEvidence(['obs-1'], { ...readers(), events: async () => ({}) }), /响应无效/)
  await assert.rejects(resolveMemoryEvidence(['obs-1'], readers([{ ...observation, evidence: null }])), /引用无效/)
  await assert.rejects(resolveMemoryEvidence(['obs-1'], readers([{ ...observation, evidence: [{ eventId: '' }] }])), /引用无效/)
})

test('stale projections and long original records are disclosed', async () => {
  const mock = readers([{ ...observation, valueText: '原'.repeat(5000) }])
  const read = mock.observations
  mock.observations = async () => ({ ...await read(), freshness: 'stale' })
  const result = await resolveMemoryEvidence(['obs-1'], mock)
  assert.match(result.warnings[0], /尚未更新/)
  assert.match(result.items[0].original, /已截断/)
})

test('practice navigation needs an explicit attempt and supported activity', () => {
  assert.equal(memoryEvidenceRoute({ ...event, attemptId: null }), null)
  assert.equal(memoryEvidenceRoute({ ...event, activity: 'other' }), null)
  assert.deepEqual(memoryEvidenceRoute({ ...event, activity: 'writing' }), { name: 'Result', params: { sessionId: 'attempt-1' } })
  assert.equal(memoryEvidenceRoute({ ...event, activity: 'writing', attemptId: '../bad' }), null)
})

test('repository uses existing host commands and propagates command errors', async () => {
  const source = readFileSync(new URL('../../../apps/writing-vue/src/api/learning-repository.js', import.meta.url), 'utf8')
  const bridge = `export async function invokeCommand(command, args) { return globalThis.__memoryEvidenceInvoke(command, args) }; export async function invokeData(command, args) { const response = await globalThis.__memoryEvidenceInvoke(command, args); if (!response.ok) throw new Error(response.error.message); return response.data }`
  const bridgeUrl = `data:text/javascript;base64,${Buffer.from(bridge).toString('base64')}`
  const formatUrl = new URL('../../../apps/writing-vue/src/utils/format.js', import.meta.url).href
  const loadable = source.replace('@/api/tauri-bridge.js', bridgeUrl).replace('@/utils/format.js', formatUrl)
  const api = await import(`data:text/javascript;base64,${Buffer.from(loadable).toString('base64')}`)
  const calls = []
  try {
    globalThis.__memoryEvidenceInvoke = (command, args) => {
      calls.push({ command, args })
      return { ok: true, data: command === 'learning_observations_get_by_ids'
        ? { observations: [observation], missingIds: [] } : { events: [event], missingIds: [] } }
    }
    await api.getMemoryEvidence(['obs-1', 'obs-1'])
    assert.deepEqual(calls, [
      { command: 'learning_observations_get_by_ids', args: { ids: ['obs-1'] } },
      { command: 'learning_events_get_evidence_by_ids', args: { ids: ['ev-1'] } }
    ])
    await assert.rejects(api.getObservationsByIds(Array.from({ length: 51 }, (_, i) => `obs-${i}`)), /1–50/)
    globalThis.__memoryEvidenceInvoke = () => ({ ok: false, error: { message: 'host failed' } })
    await assert.rejects(api.getMemoryEvidence(['obs-1']), /host failed/)
  } finally {
    delete globalThis.__memoryEvidenceInvoke
  }
})
