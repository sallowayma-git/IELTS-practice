import assert from 'node:assert/strict'
import { webcrypto } from 'node:crypto'
import test from 'node:test'
import { beginReadingLibraryQueue } from '../../../apps/writing-vue/src/modules/practice-reading/readingLibraryQueue.js'
import {
  advancePracticeLibraryQueue,
  beginPracticeLibraryQueue,
  formatLibraryPracticeDuration,
  nextPracticeLibraryEntry,
  practiceLibraryQueueQuery
} from '../../../apps/writing-vue/src/modules/practice-library/practiceLibraryQueue.js'

function setupQueueStorage() {
  const storage = {
    getItem: key => storage[key] ?? null,
    setItem: (key, value) => { storage[key] = value },
    removeItem: key => { delete storage[key] }
  }
  Object.defineProperty(globalThis, 'sessionStorage', { value: storage, configurable: true })
  if (!globalThis.crypto) Object.defineProperty(globalThis, 'crypto', { value: webcrypto, configurable: true })
}

test('the library continues its original order with independently resolved native assets', () => {
  setupQueueStorage()
  const local = { id: 'local', assetId: 'local' }
  const online = { id: 'jiufen:reading:unit-1', unitId: 'unit-1', provider: 'jiufen', activity: 'reading' }
  const last = { id: 'last', assetId: 'last' }
  const entries = [local, online, last]
  const firstQuery = beginPracticeLibraryQueue('reading', entries, local.id, local.assetId)
  entries.reverse()
  assert.deepEqual(practiceLibraryQueueQuery({ ...firstQuery, suite: 'irrelevant' }), firstQuery)
  assert.equal(nextPracticeLibraryEntry('reading', firstQuery, 'wrong-asset'), null)
  assert.equal(nextPracticeLibraryEntry('listening', firstQuery, local.assetId), null)
  assert.deepEqual(nextPracticeLibraryEntry('reading', firstQuery, local.assetId), online)

  const onlineAssetId = 'jiufen-native-resolved'
  const secondQuery = advancePracticeLibraryQueue('reading', firstQuery, online, onlineAssetId)
  assert.equal(nextPracticeLibraryEntry('reading', secondQuery, online.id), null)
  assert.deepEqual(nextPracticeLibraryEntry('reading', secondQuery, onlineAssetId), last)
  const finalQuery = advancePracticeLibraryQueue('reading', secondQuery, last, last.assetId)
  assert.equal(nextPracticeLibraryEntry('reading', finalQuery, last.assetId), null)
  assert.deepEqual(beginPracticeLibraryQueue('reading', [last], last.id, last.assetId), {})
})

test('the reading queue keeps intact multi-part exams from both providers', () => {
  setupQueueStorage()
  const local = { id: 'local', contentRef: 'first.json' }
  const whole = { id: 'whole', provider: 'jiufen', unitId: 'unit-3', parts: ['P1', 'P2', 'P3'] }
  const exam = { id: 'cam', provider: 'idictation-exam', testId: 'test-1', parts: whole.parts }
  const first = beginReadingLibraryQueue([local, whole, exam], local, local.id)
  const next = nextPracticeLibraryEntry('reading', first, local.id)
  assert.deepEqual(next, { id: whole.id, provider: whole.provider, unitId: whole.unitId, activity: 'reading' })
  const second = advancePracticeLibraryQueue('reading', first, next, 'native-whole')
  assert.deepEqual(nextPracticeLibraryEntry('reading', second, 'native-whole'),
    { id: exam.id, provider: exam.provider, testId: exam.testId, activity: 'reading' })
})

test('average time distinguishes missing duration from a measured zero', () => {
  assert.equal(formatLibraryPracticeDuration(null), '—')
  assert.equal(formatLibraryPracticeDuration(0), '0:00')
  assert.equal(formatLibraryPracticeDuration(65000), '1:05')
})
