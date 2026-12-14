import assert from 'node:assert/strict'
import { test } from 'node:test'
import { createActiveTime } from '../../../apps/writing-vue/src/composables/useActiveTime.js'

const MINUTE = 60_000

test('only time in use counts, over every visit', () => {
  let time = 0
  const clock = createActiveTime(() => time)
  assert.equal(clock.read(), 0)
  clock.touch()
  time += 4 * MINUTE
  assert.equal(clock.read(), 4 * MINUTE)
  assert.equal(clock.read(), 4 * MINUTE, 'reading changes nothing')
  clock.touch()
  time += 30 * MINUTE
  assert.equal(clock.read(), 9 * MINUTE, 'stepping away counts five minutes at most')
  clock.touch()
  time += MINUTE
  clock.pause()
  time += 2 * MINUTE
  assert.equal(clock.read(), 10 * MINUTE, 'a hidden page does not count')
  clock.reset(10 * MINUTE)
  clock.touch()
  time += MINUTE
  assert.equal(clock.read(), 11 * MINUTE, 'a resumed draft goes on from its stored time')
})
