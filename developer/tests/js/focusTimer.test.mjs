import assert from 'node:assert/strict'
import { test } from 'node:test'
import {
  SLEEP_GAP_MS, elapsedMs, isOver, isRunning, pauseTimer, resumeTimer, shownSeconds, startTimer, timerDigits, touchTimer
} from '../../../apps/writing-vue/src/modules/focus-clock/focusTimer.js'

const MINUTE = 60000

test('a countdown shows what is left and stops at zero', () => {
  const timer = startTimer(0, 25)
  assert.equal(shownSeconds(timer, 0), 1500)
  assert.equal(shownSeconds(timer, 1), 1500)
  assert.equal(shownSeconds(timer, 1000), 1499)
  assert.equal(isOver(timer, 25 * MINUTE - 1), false)
  assert.equal(isOver(timer, 25 * MINUTE), true)
  assert.equal(elapsedMs(timer, 90 * MINUTE), 25 * MINUTE)
  assert.equal(shownSeconds(timer, 90 * MINUTE), 0)
})

test('a stopwatch never ends', () => {
  const timer = startTimer(0)
  assert.equal(shownSeconds(timer, 1999), 1)
  assert.equal(isOver(timer, 600 * MINUTE), false)
})

test('a pause does not count', () => {
  let timer = pauseTimer(startTimer(0), 10 * MINUTE)
  assert.equal(isRunning(timer), false)
  assert.equal(elapsedMs(timer, 50 * MINUTE), 10 * MINUTE)
  timer = resumeTimer(timer, 50 * MINUTE)
  assert.equal(elapsedMs(timer, 52 * MINUTE), 12 * MINUTE)
  assert.equal(resumeTimer(timer, 52 * MINUTE), timer)
})

test('a throttled window keeps counting, a sleeping computer does not', () => {
  const throttled = touchTimer(startTimer(0), MINUTE)
  assert.equal(elapsedMs(throttled, 2 * MINUTE), 2 * MINUTE)
  const slept = touchTimer(throttled, MINUTE + SLEEP_GAP_MS + 1)
  assert.equal(isRunning(slept), false)
  assert.equal(elapsedMs(slept, 500 * MINUTE), MINUTE)
})

test('hours appear only when there are some', () => {
  assert.deepEqual(timerDigits(0), ['00', '00'])
  assert.deepEqual(timerDigits(1500), ['25', '00'])
  assert.deepEqual(timerDigits(3661), ['01', '01', '01'])
})
