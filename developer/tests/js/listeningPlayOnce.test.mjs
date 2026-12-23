import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { createRequire } from 'node:module'
import { test } from 'node:test'

const require = createRequire(new URL('../../../apps/writing-vue/package.json', import.meta.url))
const { computed, markRaw, reactive, ref, watch, nextTick } = require('vue')
const source = readFileSync(new URL('../../../apps/writing-vue/src/modules/practice-listening/components/ListeningAudioBar.vue', import.meta.url), 'utf8')
  .replace(/\r\n/g, '\n').split('<script setup>')[1].split('</script>')[0].replace(/^import .*$/gm, '')

const exposed = 'audio, ready, finished, heard, playError, readDuration, updateTime, handleSeeking, finishPlayback, '
  + 'togglePlayback, seek, playSegment, pauseAtCurrentPosition, guardPlay, holdRate, retryAudio, finishRestore'

function mount(options = {}) {
  const props = reactive({ audioUrl: 'a.mp3', sourcePlayback: null, loading: false, error: '', resumeSeconds: null,
    durationSeconds: 0, playOnce: true, startAtMs: 0, trackKey: 't', ...options })
  const events = []
  const hooks = { mounted: [], unmount: [] }
  const listeners = {}
  const target = {
    visibilityState: 'visible',
    addEventListener: (name, fn) => { listeners[name] = fn },
    removeEventListener: name => { delete listeners[name] }
  }
  const actions = {}
  const navigator = { mediaSession: { setActionHandler: (name, handler) => { actions[name] = handler } } }
  const bar = new Function('defineProps', 'defineEmits', 'defineExpose', 'computed', 'ref', 'watch', 'onMounted',
    'onBeforeUnmount', 't', 'document', 'window', 'navigator', `${source}; return { ${exposed} }`)(
    () => props, () => (name, value) => events.push([name, value]), () => {}, computed, ref, watch,
    fn => hooks.mounted.push(fn), fn => hooks.unmount.push(fn), key => key, target, target, navigator)
  const player = {
    duration: 120, readyState: 1, currentTime: 0, paused: true, seeking: false, plays: 0, playbackRate: 1,
    seekable: { length: 1, start: () => 0, end: () => 120 },
    pause() { this.paused = true }, play() { this.paused = false; this.plays++; return Promise.resolve() },
    load() { this.currentTime = 0 }, getAttribute: () => props.audioUrl
  }
  // Native DOM elements retain their identity inside a Vue ref.
  bar.audio.value = markRaw(player)
  hooks.mounted.forEach(fn => fn())
  return {
    bar, player, props, events, listeners, actions,
    progress: () => events.filter(([name]) => name === 'progress').map(([, value]) => value),
    load: () => bar.readDuration({ target: player }),
    tick: seconds => { player.currentTime = seconds; bar.updateTime({ target: player }) },
    unmount: () => hooks.unmount.forEach(fn => fn())
  }
}

test('a saved position is restored before playback is allowed, and never autoplays', async () => {
  const h = mount({ startAtMs: 42_000 })
  await h.bar.togglePlayback()
  assert.equal(h.player.plays, 0)
  h.load()
  assert.equal(h.player.currentTime, 42)
  assert.equal(h.player.plays, 0)
  await h.bar.togglePlayback()
  assert.equal(h.player.plays, 1)
})

test('seeking, sentence clips, rate changes and media keys cannot move or replay the recording', async () => {
  const h = mount({ startAtMs: 30_000 })
  h.load()
  h.bar.seek({ target: { value: '0' } })
  assert.equal(h.player.currentTime, 30)
  assert.equal(await h.bar.playSegment(0, 5, 'a.mp3'), false)
  for (const outside of [5, 90]) {
    h.player.currentTime = outside
    h.bar.handleSeeking()
    assert.equal(h.player.currentTime, 30)
  }
  h.player.playbackRate = 4
  h.bar.holdRate({ target: h.player })
  assert.equal(h.player.playbackRate, 1)
  for (const action of ['seekbackward', 'seekforward', 'seekto', 'stop']) assert.equal(typeof h.actions[action], 'function')
  h.unmount()
  assert.equal(h.actions.seekto, null)
})

test('progress is reported while playing and at once on pause, hide and unmount', () => {
  const h = mount()
  h.load()
  h.tick(1)
  assert.equal(h.progress().length, 0)
  h.tick(2.5)
  assert.deepEqual(h.progress().at(-1), { audioPositionMs: 2500, ended: false, immediate: false, trackKey: 't' })
  // The final timeupdate from the media element may still be queued.
  h.player.currentTime = 3
  assert.equal(h.bar.pauseAtCurrentPosition(), 3)
  assert.equal(h.progress().at(-1).audioPositionMs, 3000)
  assert.equal(h.progress().at(-1).immediate, true)
  h.tick(3.5)
  h.listeners.pagehide()
  assert.equal(h.progress().at(-1).audioPositionMs, 3500)
  h.tick(3.8)
  h.unmount()
  assert.equal(h.progress().at(-1).audioPositionMs, 3800)
})

test('a finished recording stays finished after it is opened again', async () => {
  const h = mount()
  h.load()
  h.tick(119.9)
  h.player.currentTime = 120
  h.bar.finishPlayback({ target: h.player })
  assert.deepEqual(h.progress().at(-1), { audioPositionMs: 120_000, ended: true, immediate: true, trackKey: 't' })

  for (const startAtMs of [120_000, 500_000]) {
    const again = mount({ startAtMs })
    again.load()
    assert.equal(again.bar.finished.value, true)
    assert.equal(again.progress().at(-1).audioPositionMs, 120_000)
    await again.bar.togglePlayback()
    assert.equal(again.player.plays, 0)
    again.player.paused = false
    again.bar.guardPlay({ target: again.player })
    assert.equal(again.player.paused, true)
  }
})

test('an unknown duration does not count the recording as finished', () => {
  const h = mount({ startAtMs: 50_000 })
  h.player.duration = Infinity
  h.load()
  assert.equal(h.bar.finished.value, false)
  assert.equal(h.player.currentTime, 50)
  h.player.duration = 45
  h.load()
  assert.equal(h.bar.finished.value, true)
})

test('an early end or a failed load resumes from what was actually heard', () => {
  const h = mount()
  h.load()
  h.tick(40)
  h.bar.finishPlayback({ target: h.player })
  assert.equal(h.bar.finished.value, false)
  assert.ok(h.bar.playError.value)
  h.bar.retryAudio()
  h.load()
  assert.equal(h.player.currentTime, 40)
})

test('a renewed link for the same recording keeps the position; another recording starts over', async () => {
  const h = mount()
  h.load()
  h.tick(25)
  h.props.audioUrl = 'renewed.mp3'
  await nextTick()
  assert.equal(h.events.some(([name, value]) => name === 'timeupdate' && value === 0), false)
  h.player.currentTime = 0
  h.load()
  assert.equal(h.player.currentTime, 25)

  h.props.startAtMs = 10_000
  await nextTick()
  assert.equal(h.bar.heard.value, 25)
  h.props.trackKey = 'other'
  await nextTick()
  assert.equal(h.bar.heard.value, 10)
})

test('empty or disjoint seek ranges keep replay muted until the saved position', async () => {
  for (const seekable of [
    { length: 0 },
    { length: 1, start: () => 0, end: () => 0 },
    { length: 2, start: i => [0, 60][i], end: i => [20, 120][i] }
  ]) {
    const h = mount({ startAtMs: 40_000 })
    h.player.seekable = seekable
    h.load()
    assert.equal(h.player.currentTime, 0)
    assert.equal(h.player.muted, true)
    await h.bar.togglePlayback()
    h.tick(39.9)
    assert.equal(h.player.muted, true)
    assert.equal(h.bar.heard.value, 40)
    h.tick(40)
    assert.equal(h.player.muted, false)
    assert.equal(h.player.playbackRate, 1)
    h.tick(41)
    assert.equal(h.bar.heard.value, 41)
  }
})

test('a seek ignored by the player cannot make already-heard audio audible', async () => {
  const h = mount({ startAtMs: 40_000 })
  Object.defineProperty(h.player, 'currentTime', { get: () => 0, set() {} })
  h.load()
  await h.bar.togglePlayback()
  assert.equal(h.player.plays, 1)
  assert.equal(h.player.muted, true)
  assert.equal(h.bar.heard.value, 40)
})

test('a pending seek stays locked until seeked confirms the actual time', async () => {
  const h = mount({ startAtMs: 40_000 })
  h.player.seeking = true
  h.load()
  await h.bar.togglePlayback()
  assert.equal(h.player.plays, 0)
  h.player.currentTime = 0
  h.player.seeking = false
  h.bar.finishRestore({ target: h.player })
  assert.equal(h.player.muted, true)
  h.tick(40)
  assert.equal(h.player.muted, false)
})

test('a frozen paper stops its recording and rejects both clicks and media keys', async () => {
  for (const playOnce of [true, false]) {
    const h = mount({ playOnce })
    h.load()
    await h.bar.togglePlayback()
    h.tick(12)
    h.props.blocked = true
    assert.equal(h.player.paused, true)
    await h.bar.togglePlayback()
    assert.equal(h.player.plays, 1)
    h.player.paused = false
    h.bar.guardPlay({ target: h.player })
    assert.equal(h.player.paused, true)
    h.props.blocked = false
    await h.bar.togglePlayback()
    assert.equal(h.player.currentTime, 12)
  }
})

test('without playOnce nothing new happens', () => {
  const h = mount({ playOnce: false, startAtMs: 42_000 })
  h.load()
  assert.equal(h.player.currentTime, 0)
  h.tick(60)
  h.bar.seek({ target: { value: '5' } })
  h.unmount()
  assert.equal(h.progress().length, 0)
  assert.deepEqual(h.actions, {})
})
