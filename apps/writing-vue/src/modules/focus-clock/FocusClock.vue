<template>
  <Teleport to="body">
    <dialog id="fullscreen-clock-overlay" ref="dialog" class="focus-clock" :class="{ awake }"
      :aria-label="label" :data-mode="session.mode" :data-phase="timer?.phase" tabindex="-1"
      @cancel.prevent="close" @keydown.esc.stop.prevent="close" @keydown="wake"
      @keydown.left.prevent="cycle(-1)" @keydown.right.prevent="cycle(1)" @keydown.space="onSpace"
      @pointermove="wake" @pointerdown="wake" @focusin="wake">
      <header v-if="timer" class="clock-title" role="status">
        <b v-if="linkedTask">{{ linkedTask.title }}</b><span>{{ phaseLabel }}</span>
        <span v-if="session.task && !linkedTask && !completed">{{ t('focus.unlinked') }}</span>
        <span v-else-if="clockError" role="alert">{{ clockError }}</span>
      </header>
      <time :datetime="timer ? `PT${shown}S` : now.toISOString()" :aria-label="digits.join(':')" :data-face="face" aria-live="off">
        <svg v-if="face === 'analog'" viewBox="-160 -160 320 320" aria-hidden="true">
          <defs>
            <linearGradient id="dial-rim" x2="0.3" y2="1">
              <stop stop-color="#f3f4f5" />
              <stop offset=".42" stop-color="#65676d" />
              <stop offset=".8" stop-color="#303135" />
              <stop offset="1" stop-color="#aaaeb6" />
            </linearGradient>
            <radialGradient id="dial-paper" cx=".4" cy=".34" r=".68">
              <stop stop-color="white" />
              <stop offset=".89" stop-color="#f1f1ef" />
              <stop offset="1" stop-color="#cbcbc9" />
            </radialGradient>
          </defs>
          <circle r="159" fill="url(#dial-rim)" />
          <circle r="155" fill="url(#dial-paper)" stroke="#151517" stroke-width="2" />
          <g v-for="n in 60" :key="n" :transform="'rotate(' + n * 6 + ')'">
            <path v-if="n % 5" d="M0 -147v7" stroke="#68686a" stroke-width="1.5" />
            <path v-else d="M0 -148v14" stroke="#111113" stroke-width="3.5" />
          </g>
          <text v-for="n in 12" :key="n" text-anchor="middle" fill="#131315"
            :x="111 * Math.sin(n * Math.PI / 6)" :y="12 - 111 * Math.cos(n * Math.PI / 6)">{{ n }}</text>
          <g stroke-linecap="round" class="hands">
            <path v-if="!timer" d="M0 5V-78" stroke="#101012" stroke-width="10" :transform="'rotate(' + hours * 30 + ')'" />
            <path d="M0 6V-123" stroke="#101012" stroke-width="6" :transform="'rotate(' + minuteHand * 6 + ')'" />
            <circle r="8" />
            <path d="M0 32V-142" stroke="#ff6900" stroke-width="2" :transform="'rotate(' + seconds * 6 + ')'" />
            <circle r="5" fill="#ff6900" /><circle r="2" fill="#141414" />
          </g>
        </svg>
        <div v-else-if="face === 'flip'" class="flip" aria-hidden="true">
          <div v-for="(value, i) in digits" :key="i" class="leaf">
            <span class="half top">{{ value }}</span>
            <span class="half bottom">{{ value }}</span>
            <div v-if="previous.length === digits.length && previous[i] !== value" :key="`${i}-${value}`" class="flap-group">
              <span class="half bottom waiting">{{ previous[i] }}</span>
              <span class="half top folding">{{ previous[i] }}</span>
              <span class="half bottom falling">{{ value }}</span>
            </div>
          </div>
        </div>
        <span v-else class="digital">{{ digits.join(':') }}</span>
      </time>
      <button class="clock-close-btn" type="button" :aria-label="t('reading.close-clock')" data-clock-close @click="close">
        <svg viewBox="0 0 24 24" width="24" height="24" aria-hidden="true">
          <path d="M5 5l14 14M19 5L5 19" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" />
        </svg>
      </button>
      <div v-if="timer" class="clock-controls" :class="{ 'is-over': over }">
        <div v-if="canSetLength" class="clock-row" role="group" :aria-label="t('focus.length')" :inert="pending">
          <button v-for="count in FOCUS_MINUTES" :key="count" type="button" class="clock-btn is-length" :aria-pressed="minutes === count"
            :data-focus-minutes="count" @click="begin(count)">{{ t('focus.minutes', { count }) }}</button>
        </div>
        <div class="clock-row">
          <template v-if="over">
            <button type="button" class="clock-btn" :disabled="pending" data-focus-again @click="begin()">{{ t('focus.again') }}</button>
            <button v-if="timer.phase === 'focus'" type="button" class="clock-btn" :disabled="pending" data-focus-break @click="rest">{{ t('focus.break') }}</button>
          </template>
          <button v-else type="button" class="clock-btn" :disabled="pending" data-focus-pause @click="togglePause">{{ t(running ? 'focus.pause' : 'focus.resume') }}</button>
          <button v-if="(linkedTask || completed) && (over || !running)" type="button" class="clock-btn" :disabled="pending || completed" data-focus-complete @click="complete">{{ t(completed ? 'focus.completed-task' : 'focus.complete-task') }}</button>
          <button type="button" class="clock-btn" data-focus-end @click="close">{{ t('focus.end') }}</button>
        </div>
      </div>
      <div class="faces">
        <button v-for="mode in modes" :key="mode" type="button" :aria-label="t(mode.label)"
          :aria-pressed="face === mode.id" @click="face = mode.id"></button>
      </div>
    </dialog>
  </Teleport>
</template>

<script setup>
import { computed, onBeforeUnmount, onMounted, ref, shallowRef, watch } from 'vue'
import { t } from '@/i18n/index.js'
import { useChecklist } from '@/modules/checklist/useChecklist.js'
import { playChime } from './chime.js'
import { closeFocusClock } from './focusClock.js'
import {
  BREAK_MINUTES, FOCUS_MINUTES, elapsedMs, isOver, isRunning, pauseTimer, resumeTimer,
  shownSeconds, startTimer, timerDigits, touchTimer
} from './focusTimer.js'

// The wall clock, the stopwatch and the countdown share the faces: the first
// shows the time of day, the others show `timer`.
const props = defineProps({ session: { type: Object, required: true } })
const store = useChecklist()
const modes = [
  { id: 'analog', label: 'reading.clock-analog' },
  { id: 'flip', label: 'reading.clock-flip' },
  { id: 'digital', label: 'reading.clock-digital' },
  { id: 'dim', label: 'reading.clock-dim' }
]
const LENGTH_KEY = 'ielts-evo:focus-minutes'
const storedLength = Number(localStorage.getItem(LENGTH_KEY))
const minutes = ref(FOCUS_MINUTES.includes(storedLength) ? storedLength : 25)

const face = ref('analog')
const dialog = ref(null)
const awake = ref(true)
const now = ref(new Date())
const timer = shallowRef(null)
/** Full minutes of this round already added to the task. */
let savedMinutes = 0
const completed = ref(false)
const clockError = ref('')
const linkedTask = shallowRef(props.session.task)
const pending = computed(() => Boolean(linkedTask.value && store.pending(linkedTask.value)))

// A submission or a sync can advance a repeat while the timer is still open.
// Once unlinked, resuming or starting another round keeps the timer independent.
watch(() => linkedTask.value && store.findTask(linkedTask.value.id), (current) => {
  if (!current || current.status !== 'open' || current.occurrence !== linkedTask.value?.occurrence) {
    linkedTask.value = null
  }
})

const running = computed(() => isRunning(timer.value))
const over = computed(() => isOver(timer.value, now.value.getTime()))
const shown = computed(() => shownSeconds(timer.value, now.value.getTime()))
const canSetLength = computed(() => props.session.mode === 'down' && timer.value.phase === 'focus'
  && (over.value || !running.value || elapsedMs(timer.value, now.value.getTime()) < 60000))
const label = computed(() => t({ clock: 'reading.full-screen-clock', up: 'focus.stopwatch', down: 'focus.countdown' }[props.session.mode]))
const phaseLabel = computed(() => {
  if (timer.value.phase === 'break') return t(over.value ? 'focus.break-over' : 'focus.on-break')
  return over.value ? t('focus.over') : label.value
})

const seconds = computed(() => timer.value ? shown.value % 60 : now.value.getSeconds())
const minuteHand = computed(() => timer.value ? (shown.value / 60) % 60 : now.value.getMinutes() + seconds.value / 60)
const hours = computed(() => now.value.getHours() + minuteHand.value / 60)
const digits = computed(() => timer.value
  ? timerDigits(shown.value)
  : [now.value.getHours(), now.value.getMinutes(), now.value.getSeconds()].map((value) => String(value).padStart(2, '0')))
const previous = ref([])
let tickTimer
let idleTimer

/** Redraw at `at`, and settle what happened since the last tick. */
function refresh(at) {
  const before = digits.value
  const wasOver = timer.value && over.value
  if (timer.value) timer.value = touchTimer(timer.value, at)
  now.value = new Date(at)
  if (before.join() !== digits.value.join()) previous.value = before
  if (!timer.value) return
  saveMinutes()
  if (over.value && !wasOver) {
    playChime()
    wake()
  }
}

/** Tick on the second boundary of whatever the face shows. */
function tick() {
  clearTimeout(tickTimer)
  const at = Date.now()
  refresh(at)
  const phase = timer.value ? elapsedMs(timer.value, at) : at
  tickTimer = window.setTimeout(tick, Math.max(16, 1000 - phase % 1000 + 15))
}

function saveMinutes() {
  const task = linkedTask.value
  if (!task || pending.value || timer.value.phase !== 'focus') return
  const full = Math.floor(elapsedMs(timer.value, now.value.getTime()) / 60000)
  if (full <= savedMinutes) return
  const added = full - savedMinutes
  savedMinutes = full
  void store.run({ kind: 'focus', id: task.id, occurrence: task.occurrence ?? null, seconds: added * 60 })
    .then((result) => { if (!result) clockError.value = store.error })
}

function start(length, phase) {
  savedMinutes = 0
  const at = Date.now()
  now.value = new Date(at)
  timer.value = startTimer(at, length, phase)
  previous.value = []
  tick()
}

function begin(length = minutes.value) {
  if (props.session.mode === 'up') return start(null)
  minutes.value = length
  localStorage.setItem(LENGTH_KEY, String(length))
  start(length)
}

const rest = () => start(BREAK_MINUTES, 'break')

function togglePause() {
  if (pending.value) return
  const at = Date.now()
  timer.value = (running.value ? pauseTimer : resumeTimer)(timer.value, at)
  tick()
}

function onSpace(event) {
  if (!timer.value || over.value || event.target.closest('button')) return
  event.preventDefault()
  togglePause()
}

async function complete() {
  const task = linkedTask.value
  if (!task || pending.value) return
  if (!await store.act('complete', task.id, task)) {
    clockError.value = store.error
    return
  }
  clockError.value = ''
  linkedTask.value = null
  completed.value = true
}

function wake() {
  awake.value = true
  clearTimeout(idleTimer)
  idleTimer = window.setTimeout(() => { awake.value = false }, 2400)
}

function cycle(step) {
  const index = modes.findIndex((mode) => mode.id === face.value)
  face.value = modes[(index + step + modes.length) % modes.length].id
}

function close() {
  dialog.value.close()
  closeFocusClock()
}

if (props.session.mode !== 'clock') timer.value = startTimer(now.value.getTime(), props.session.mode === 'up' ? null : minutes.value)

onMounted(() => {
  dialog.value.showModal()
  dialog.value.focus()
  tick()
  wake()
})
onBeforeUnmount(() => {
  clearTimeout(tickTimer)
  clearTimeout(idleTimer)
  dialog.value.close()
})
</script>

<style scoped>
dialog.focus-clock {
  position: fixed;
  inset: 0;
  margin: 0;
  padding: 0;
  border: 0;
  width: 100%;
  height: 100%;
  max-width: none;
  max-height: none;
  background: #000;
  color: #fff;
  outline: none;
  overflow: hidden;
  user-select: none;
  font-family: -apple-system, 'Segoe UI', sans-serif;
  font-variant-numeric: tabular-nums;
}
.focus-clock[open] { display: grid; place-items: center; }
.focus-clock::backdrop { background: #000; }
.focus-clock:not(.awake) { cursor: none; }
time { display: block; line-height: 1; }
time > svg { display: block; width: min(86vw, 74vh); }
text { font-size: 34px; font-weight: 500; }
.hands { filter: drop-shadow(0 2px 1.5px #0003); }
.digital { font-size: min(20vw, 46vh); font-weight: 400; letter-spacing: -.035em; }
[data-face=dim] .digital { font-size: min(17vw, 31vh); font-weight: 300; color: #494949; }

.flip { display: flex; font: bold min(22vw, 42vh)/1.28 Arial, sans-serif; gap: .065em; }
.leaf {
  position: relative;
  width: 1.29em;
  height: 1.28em;
  perspective: 4.5em;
  color: #f5f4ef;
  letter-spacing: -.045em;
}
.flap-group {
  position: absolute;
  inset: 0;
  transform-style: preserve-3d;
  pointer-events: none;
}
.half {
  display: block;
  position: absolute;
  inset-inline: 0;
  height: 50%;
  text-align: center;
  overflow: hidden;
  backface-visibility: hidden;
  background: linear-gradient(#313133, #232325);
}
.top {
  top: 0;
  transform-origin: bottom;
  border-radius: .08em .08em 0 0;
  box-shadow: inset 0 1px #ffffff30;
}
.bottom {
  bottom: 0;
  transform-origin: top;
  line-height: 0;
  border-radius: 0 0 .08em .08em;
  background: linear-gradient(#38383b, #262628);
}
.leaf::after {
  content: '';
  position: absolute;
  top: 50%;
  left: 0;
  z-index: 5;
  width: 100%;
  height: max(2px, .014em);
  transform: translateY(-50%);
  background: #050505;
  box-shadow: 0 1px #ffffff17;
}
.waiting { z-index: 2; animation: conceal .22s step-end forwards; }
.folding { z-index: 3; animation: fold .22s ease-in forwards; will-change: transform; }
.falling { z-index: 4; animation: unfold .26s .22s ease-out both; will-change: transform; }
@keyframes conceal { to { visibility: hidden; } }
@keyframes fold { from { transform: rotateX(0deg); } to { transform: rotateX(-90deg); filter: brightness(.4); } }
@keyframes unfold { from { transform: rotateX(90deg); filter: brightness(.4); } to { transform: rotateX(0deg); filter: brightness(1); } }

.focus-clock button {
  padding: 0;
  background: transparent;
  color: #fff;
  border: none;
  display: grid;
  place-items: center;
  cursor: pointer;
  border-radius: 50%;
}
.clock-close-btn, .faces, .clock-title, .clock-controls { position: absolute; opacity: 0; transition: opacity .25s; }
.clock-close-btn { right: 2vw; top: 2vh; width: 44px; height: 44px; }
.faces { bottom: 3vh; left: 50%; transform: translateX(-50%); display: flex; }
.awake :is(.faces, .clock-close-btn, .clock-title, .clock-controls), .clock-title, .clock-controls.is-over { opacity: 1; }
.focus-clock:not(.awake) .clock-title { opacity: .55; }
/* A timer leaves room above and below the face for the task and the buttons. */
.focus-clock:not([data-mode=clock]) time > svg { width: min(80vw, 60vh); }
.clock-title { top: 4vh; display: grid; gap: 6px; max-width: 70vw; text-align: center; font-size: 15px; color: #b9b9bd; }
.clock-title b { overflow: hidden; color: #fff; font-size: 20px; font-weight: 600; text-overflow: ellipsis; white-space: nowrap; }
.clock-controls { bottom: calc(3vh + 46px); display: grid; gap: 10px; justify-items: center; }
.clock-row { display: flex; flex-wrap: wrap; justify-content: center; gap: 10px; }
.focus-clock .clock-btn { min-height: 38px; padding: 0 18px; border: 1px solid #ffffff3d; border-radius: 999px; font: inherit; font-size: 14px; }
.focus-clock .clock-btn:is(:hover, [aria-pressed=true]):not(:disabled) { background: #ffffff24; }
.focus-clock .clock-btn:disabled { color: #9a9a9e; cursor: default; }
.focus-clock .clock-btn.is-length { min-height: 32px; padding: 0 13px; border-color: transparent; color: #c9c9cd; font-size: 13px; }
.focus-clock:not(.awake) button { cursor: none; }
.focus-clock button:focus-visible { outline: 2px solid white; }
.focus-clock .clock-close-btn:hover { background: #ffffff21; }
.faces button { width: 34px; height: 40px; }
.faces button::after { content: ''; width: 7px; height: 7px; border-radius: 50%; background: #666; }
.faces button:is(:hover, [aria-pressed=true])::after { background: white; }
@media (prefers-reduced-motion: reduce) {
  .waiting, .folding, .falling { display: none; }
  .clock-close-btn, .faces, .clock-title, .clock-controls { transition: none; }
}
</style>
