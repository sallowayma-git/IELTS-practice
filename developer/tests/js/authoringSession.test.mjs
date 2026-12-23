import assert from 'node:assert/strict'
import { test } from 'node:test'

const { createHistory, createSaver } = await import(new URL('../../../apps/writing-vue/src/modules/authoring/session.js', import.meta.url))

test('typing in one field is one undo step', () => {
  const history = createHistory('')
  history.push('a', 'title')
  history.push('ab', 'title')
  history.push('list')
  assert.equal(history.undo(), 'ab')
  assert.equal(history.undo(), '')
  assert.equal(history.redo(), 'ab')
  history.push('abc', 'title')
  assert.equal(history.canRedo, false)
  history.seal()
  history.push('abcd', 'title')
  assert.equal(history.undo(), 'abc')
})

function saver(send) {
  return createSaver({ paper: 'start', revision: 1, send, delay: 60_000 })
}

test('one save at a time, and flush stores the latest paper', async () => {
  const calls = []
  let release
  const subject = saver((revision, paper) => {
    calls.push([revision, paper])
    return new Promise((resolve) => { release = () => resolve({ revision: revision + 1 }) })
  })
  subject.change('one')
  const first = subject.flush()
  subject.change('two')
  const second = subject.flush()
  assert.equal(calls.length, 1)
  release()
  await new Promise((resolve) => setImmediate(resolve))
  release()
  assert.deepEqual(await Promise.all([first, second]), [true, true])
  assert.deepEqual(calls, [[1, 'one'], [2, 'two']])
  assert.equal(subject.status, 'saved')
  subject.stop()
})

test('a failed save keeps the paper for the next try', async () => {
  let fail = true
  const sent = []
  const subject = saver(async (revision, paper) => {
    if (fail) throw new Error('disk')
    sent.push(paper)
    return { revision: revision + 1 }
  })
  subject.change('typed')
  assert.equal(await subject.flush(), false)
  assert.equal(subject.status, 'failed')
  fail = false
  assert.equal(await subject.flush(), true)
  assert.deepEqual(sent, ['typed'])
})

test('a paper changed while publishing is saved afterwards', async () => {
  const sent = []
  const subject = saver(async (revision, paper) => {
    sent.push([revision, paper])
    return { revision: revision + 1 }
  })
  subject.change('published')
  let release
  const publishing = subject.publish((revision) => new Promise((resolve) => {
    release = () => resolve({ revision: revision + 5 })
  }))
  await new Promise((resolve) => setImmediate(resolve))
  subject.change('typed meanwhile')
  const flushed = subject.flush()
  await new Promise((resolve) => setImmediate(resolve))
  assert.deepEqual(sent, [[1, 'published']])
  release()
  await publishing
  assert.equal(await flushed, true)
  assert.deepEqual(sent, [[1, 'published'], [7, 'typed meanwhile']])
  subject.stop()
})

test('publishing leaves an unsent change dirty', async () => {
  const subject = saver(async (revision) => ({ revision: revision + 1 }))
  await subject.publish(async (revision) => {
    subject.change('late')
    return { revision }
  })
  assert.equal(subject.status, 'dirty')
  subject.stop()
})

test('publishing needs a stored paper and reports a conflict', async () => {
  const failing = saver(async () => { throw new Error('disk') })
  failing.change('typed')
  assert.equal(await failing.publish(() => assert.fail('must not publish')), null)

  const subject = saver(async (revision) => ({ revision: revision + 1 }))
  const conflict = Object.assign(new Error('old'), { code: 'authoring.conflict' })
  await assert.rejects(subject.publish(async () => { throw conflict }), conflict)
  assert.equal(subject.status, 'conflict')
  // Nothing is unsaved, so the page may be left; the conflict still stands.
  assert.equal(await subject.flush(), true)
  assert.equal(subject.status, 'conflict')
  subject.change('typed')
  assert.equal(await subject.flush(), false)
})

test('a conflict stops saving until the learner chooses', async () => {
  const sent = []
  const subject = saver(async (revision, paper) => {
    if (revision === 1) throw Object.assign(new Error('old'), { code: 'authoring.conflict' })
    sent.push([revision, paper])
    return { revision: revision + 1 }
  })
  subject.change('mine')
  assert.equal(await subject.flush(), false)
  subject.change('mine, more')
  assert.equal(await subject.flush(), false)
  assert.equal(subject.status, 'conflict')
  assert.equal(await subject.overwrite(5), true)
  assert.deepEqual(sent, [[5, 'mine, more']])
  subject.stop()
})
