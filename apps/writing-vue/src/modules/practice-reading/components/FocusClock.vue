<template>
  <Teleport to="body">
    <dialog id="fullscreen-clock-overlay" ref="dialog" class="focus-clock" :class="{ awake }"
      :aria-label="t('reading.full-screen-clock')" tabindex="-1"
      @cancel.prevent="close" @keydown.esc.stop.prevent="close" @keydown="wake"
      @keydown.left.prevent="cycle(-1)" @keydown.right.prevent="cycle(1)"
      @pointermove="wake" @pointerdown="wake" @focusin="wake">
      <time :datetime="now.toISOString()" :aria-label="digits.join(':')" :data-face="face" aria-live="off">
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
            <path d="M0 5V-78" stroke="#101012" stroke-width="10" :transform="'rotate(' + hours * 30 + ')'" />
            <path d="M0 6V-123" stroke="#101012" stroke-width="6" :transform="'rotate(' + minutes * 6 + ')'" />
            <circle r="8" />
            <path d="M0 32V-142" stroke="#ff6900" stroke-width="2" :transform="'rotate(' + seconds * 6 + ')'" />
            <circle r="5" fill="#ff6900" /><circle r="2" fill="#141414" />
          </g>
        </svg>
        <div v-else-if="face === 'flip'" class="flip" aria-hidden="true">
          <div v-for="(value, i) in digits" :key="i" class="leaf">
            <span class="half top">{{ value }}</span>
            <span class="half bottom">{{ value }}</span>
            <div v-if="previous[i] !== value" :key="`${i}-${value}`" class="flap-group">
              <span class="half bottom waiting">{{ previous[i] }}</span>
              <span class="half top folding">{{ previous[i] }}</span>
              <span class="half bottom falling">{{ value }}</span>
            </div>
          </div>
        </div>
        <span v-else class="digital">{{ digits.join(':') }}</span>
      </time>
      <button class="clock-close-btn" type="button" :aria-label="t('reading.close-clock')" @click="close">
        <svg viewBox="0 0 24 24" width="24" height="24" aria-hidden="true">
          <path d="M5 5l14 14M19 5L5 19" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" />
        </svg>
      </button>
      <div class="faces">
        <button v-for="mode in modes" :key="mode" type="button" :aria-label="t(mode.label)"
          :aria-pressed="face === mode.id" @click="face = mode.id"></button>
      </div>
    </dialog>
  </Teleport>
</template>

<script setup>
import { computed, onBeforeUnmount, onMounted, ref } from 'vue'
import { t } from '@/i18n/index.js'

const emit = defineEmits(['close'])
const modes = [
  { id: 'analog', label: 'reading.clock-analog' },
  { id: 'flip', label: 'reading.clock-flip' },
  { id: 'digital', label: 'reading.clock-digital' },
  { id: 'dim', label: 'reading.clock-dim' }
]
const face = ref('analog')
const dialog = ref(null)
const awake = ref(true)
const now = ref(new Date())
const seconds = computed(() => now.value.getSeconds())
const minutes = computed(() => now.value.getMinutes() + seconds.value / 60)
const hours = computed(() => now.value.getHours() + minutes.value / 60)
const digits = computed(() => [now.value.getHours(), now.value.getMinutes(), seconds.value]
  .map(value => String(value).padStart(2, '0')))
const previous = ref(digits.value)
let tickTimer
let idleTimer

function tick() {
  const next = new Date()
  const nextDigits = [next.getHours(), next.getMinutes(), next.getSeconds()]
    .map(value => String(value).padStart(2, '0'))
  if (nextDigits.some((value, i) => value !== digits.value[i])) {
    previous.value = digits.value
    now.value = next
  }
  tickTimer = window.setTimeout(tick, Math.max(16, 1000 - next.getMilliseconds() + 15))
}

function wake() {
  awake.value = true
  clearTimeout(idleTimer)
  idleTimer = window.setTimeout(() => { awake.value = false }, 2400)
}

function cycle(step) {
  const index = modes.findIndex(mode => mode.id === face.value)
  face.value = modes[(index + step + modes.length) % modes.length].id
}

function close() {
  dialog.value.close()
  emit('close')
}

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
.clock-close-btn, .faces { position: absolute; opacity: 0; transition: opacity .25s; }
.clock-close-btn { right: 2vw; top: 2vh; width: 44px; height: 44px; }
.faces { bottom: 3vh; left: 50%; transform: translateX(-50%); display: flex; }
.awake :is(.faces, .clock-close-btn) { opacity: 1; }
.focus-clock:not(.awake) button { cursor: none; }
.focus-clock button:focus-visible { outline: 2px solid white; }
.focus-clock .clock-close-btn:hover { background: #ffffff21; }
.faces button { width: 34px; height: 40px; }
.faces button::after { content: ''; width: 7px; height: 7px; border-radius: 50%; background: #666; }
.faces button:is(:hover, [aria-pressed=true])::after { background: white; }
@media (prefers-reduced-motion: reduce) {
  .waiting, .folding, .falling { display: none; }
  .clock-close-btn, .faces { transition: none; }
}
</style>
