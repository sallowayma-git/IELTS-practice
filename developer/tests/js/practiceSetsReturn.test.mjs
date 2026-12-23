import assert from 'node:assert/strict'
import { test } from 'node:test'
import { historyReturnPath, installHistoryReturn, returnLabelKey, returnToHistory } from '../../../apps/writing-vue/src/modules/history/return.js'

/** A minimal browser history and router that push, replace and go. */
function browser(t, start) {
  const entries = [{ route: start, state: { position: 0 } }]
  let index = 0
  let after = () => {}
  globalThis.window = {
    history: {
      get state() { return entries[index].state },
      replaceState: (state) => { entries[index].state = state }
    }
  }
  t.after(() => { delete globalThis.window })
  const router = {
    afterEach: (hook) => { after = hook },
    push(route) {
      const from = entries[index].route
      entries.length = index + 1
      entries.push({ route, state: { position: index + 1, back: from.fullPath } })
      index += 1
      after(route, from)
    },
    go(steps) {
      const from = entries[index].route
      index += steps
      after(entries[index].route, from)
    },
    back() { router.go(-1) },
    replace(path) { entries[index].route = { fullPath: path } }
  }
  installHistoryReturn(router)
  after(start, { fullPath: '/' })
  return { router, current: () => entries[index].route }
}

const page = (name, fullPath) => ({ name, fullPath })
const set = page('PracticeSetSession', '/sets/session/s1')
const history = page('History', '/history?activity=writing')

test('an essay opened from a set returns to it from its result', (t) => {
  const { router, current } = browser(t, set)
  router.push(page('Compose', '/writing?topicId=w'))
  router.push(page('Evaluating', '/evaluating/a'))
  const result = page('Result', '/result/a')
  router.push(result)
  assert.equal(historyReturnPath(result), set.fullPath)
  assert.equal(returnToHistory(router, result), true)
  assert.equal(current(), set)
})

test('listening practice returns to the set', (t) => {
  const { router } = browser(t, set)
  const exam = page('PracticeListening', '/listening/l1')
  router.push(exam)
  assert.equal(historyReturnPath(exam), set.fullPath)
})

test('a paper tried from My questions returns to where it was opened', (t) => {
  for (const [name, path, key] of [
    ['MyQuestions', '/my-questions', 'authoring.back-to-my-questions'],
    ['ExamEditor', '/my-questions/e1', 'authoring.back-to-editor']
  ]) {
    const start = page(name, path)
    const { router, current } = browser(t, start)
    router.push(page('PracticeReading', '/reading/user-e1-v1'))
    const review = page('PracticeReadingReview', '/reading/user-e1-v1/review/a')
    router.push(review)
    assert.equal(returnLabelKey(historyReturnPath(review)), key)
    assert.equal(returnToHistory(router, review), true)
    assert.equal(current(), start)
  }
  assert.equal(returnLabelKey(history.fullPath), null)
})

test('the records list still only claims its own pages', (t) => {
  const { router } = browser(t, history)
  const compose = page('Compose', '/writing')
  router.push(compose)
  assert.equal(historyReturnPath(compose), null)
  assert.equal(returnToHistory(router, compose), false)
})
