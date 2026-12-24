<template>
  <Teleport to="#app > .app-shell" defer>
    <div v-if="tour.open" class="guided-tour" data-guided-tour @keydown.tab="trapTab">
      <div v-if="rect" class="guided-tour__spot" :style="spotStyle" aria-hidden="true"></div>
      <div v-else class="guided-tour__dim" aria-hidden="true"></div>

      <section
        ref="card"
        class="guided-tour__card"
        :class="{ 'is-centered': !cardPos, 'is-ready': ready }"
        :style="cardStyle"
        role="dialog"
        aria-modal="true"
        aria-labelledby="guided-tour-title"
        aria-describedby="guided-tour-body"
        tabindex="-1"
        data-tour-card
      >
        <div class="guided-tour__head">
          <AppLogo v-if="isWelcome" :size="56" />
          <button
            v-if="depth > 0"
            class="btn btn-ghost btn-sm guided-tour__back"
            type="button"
            :aria-label="t('settings.back')"
            :title="t('settings.back')"
            data-tour-back
            @click="go(index - 1)"
          >←</button>
          <p class="guided-tour__eyebrow">
            <span>{{ pick(current.chapter.title) }}</span>
            <span v-if="!isWelcome" class="t-num" data-tour-progress>{{ t('tour.progress', { current: chapterNumber, total: CHAPTERS.length }) }}</span>
          </p>
        </div>
        <h3 id="guided-tour-title" class="guided-tour__title">{{ pick(current.title) }}</h3>
        <p id="guided-tour-body" class="guided-tour__body">{{ pick(current.body) }}</p>

        <div v-if="isWelcome" class="guided-tour__chapters" role="group" :aria-label="t('tour.start-from')">
          <span class="guided-tour__chapters-label">{{ t('tour.start-from') }}</span>
          <button
            v-for="chapter in CHAPTERS"
            :key="chapter.id"
            class="guided-tour__chip"
            type="button"
            :data-tour-chapter="chapter.id"
            @click="go(firstStepOf(chapter))"
          >{{ pick(chapter.title) }}</button>
        </div>

        <div v-if="current.chapter.steps.length > 1" class="guided-tour__dots" aria-hidden="true">
          <span
            v-for="(step, i) in current.chapter.steps"
            :key="step.id"
            class="guided-tour__dot"
            :class="{ 'is-current': i === depth }"
          ></span>
        </div>

        <div class="guided-tour__actions">
          <button v-if="!isLast" class="btn btn-ghost btn-sm" type="button" data-tour-skip @click="finish('skipped')">{{ t(isWelcome ? 'tour.later' : 'tour.end') }}</button>
          <span class="guided-tour__spacer"></span>
          <button v-if="!isWelcome && nextChapter" class="btn btn-secondary btn-sm" type="button" data-tour-skip-chapter @click="go(firstStepOf(nextChapter))">{{ t('tour.skip-chapter') }}</button>
          <button class="btn btn-primary btn-sm" type="button" data-tour-next @click="next">{{ nextLabel }}</button>
        </div>
      </section>
    </div>
  </Teleport>
</template>

<script setup>
import { t } from '@/i18n/index.js'
import { computed, nextTick, onBeforeUnmount, ref, watch } from 'vue'
import { useRouter } from 'vue-router'
import AppLogo from '@/components/AppLogo.vue'
import { focusFirstUsable } from '@/composables/useModal.js'
import { CHAPTERS, TOUR_STEPS, firstStepOf, pick } from './tourSteps.js'
import { recordTourResult, tour } from './useGuidedTour.js'

const TARGET_WAIT_MS = 2000
const TARGET_POLL_MS = 100
const SPOT_PAD = 6
const MARGIN = 12
const GAP = 14

const router = useRouter()
const card = ref(null)
const index = ref(0)
const rect = ref(null)
const cardPos = ref(null)
const ready = ref(false)
const current = computed(() => TOUR_STEPS[index.value])
const isWelcome = computed(() => index.value === 0)
const isLast = computed(() => index.value === TOUR_STEPS.length - 1)
// Position inside the chapter: 0 is the overview card, the rest are details.
const depth = computed(() => index.value - firstStepOf(current.value.chapter))
const chapterNumber = computed(() => CHAPTERS.indexOf(current.value.chapter) + 1)
const nextChapter = computed(() => CHAPTERS[chapterNumber.value])
const nextLabel = computed(() => {
  if (isWelcome.value) return t('tour.begin')
  return t(isLast.value ? 'settings.done' : 'settings.next')
})

let targetEl = null
let opener = null
let sequence = 0
let frame = 0

const spotStyle = computed(() => ({
  left: `${rect.value.left - SPOT_PAD}px`,
  top: `${rect.value.top - SPOT_PAD}px`,
  width: `${rect.value.width + 2 * SPOT_PAD}px`,
  height: `${rect.value.height + 2 * SPOT_PAD}px`
}))
const cardStyle = computed(() => (cardPos.value ? { left: `${cardPos.value.left}px`, top: `${cardPos.value.top}px` } : null))

const visible = (el) => el.getClientRects().length > 0

async function ensureRoute(route) {
  if (router.resolve(route).fullPath === router.currentRoute.value.fullPath) return
  await router.push(route).catch(() => {})
}

async function waitForTarget(selector, token) {
  for (let waited = 0; waited <= TARGET_WAIT_MS && token === sequence; waited += TARGET_POLL_MS) {
    const el = document.querySelector(selector)
    if (el && visible(el)) return el
    await new Promise((resolve) => setTimeout(resolve, TARGET_POLL_MS))
  }
  return null
}

// Try the preferred side, then the others; null means "no side fits", and the
// card is pinned to a corner (large targets) instead.
function place(box, size) {
  const vw = window.innerWidth
  const vh = window.innerHeight
  const sides = {
    bottom: () => ({ left: box.left + box.width / 2 - size.width / 2, top: box.top + box.height + SPOT_PAD + GAP }),
    top: () => ({ left: box.left + box.width / 2 - size.width / 2, top: box.top - SPOT_PAD - GAP - size.height }),
    right: () => ({ left: box.left + box.width + SPOT_PAD + GAP, top: box.top + box.height / 2 - size.height / 2 }),
    left: () => ({ left: box.left - SPOT_PAD - GAP - size.width, top: box.top + box.height / 2 - size.height / 2 })
  }
  const order = [current.value.placement || 'bottom', 'bottom', 'top', 'right', 'left']
  for (const side of order) {
    const pos = sides[side]()
    const left = Math.min(Math.max(pos.left, MARGIN), vw - size.width - MARGIN)
    const top = Math.min(Math.max(pos.top, MARGIN), vh - size.height - MARGIN)
    const clear = side === 'bottom' || side === 'top' ? top === pos.top : left === pos.left
    if (clear) return { left, top }
  }
  return { left: Math.max(MARGIN, vw - size.width - GAP), top: Math.max(MARGIN, vh - size.height - GAP) }
}

function measure() {
  frame = 0
  if (!tour.open) return
  if (!targetEl || !targetEl.isConnected || !visible(targetEl)) {
    rect.value = null
    cardPos.value = null
    return
  }
  const box = targetEl.getBoundingClientRect()
  rect.value = { left: box.left, top: box.top, width: box.width, height: box.height }
  const el = card.value
  if (el) cardPos.value = place(rect.value, { width: el.offsetWidth, height: el.offsetHeight })
}

function schedule() {
  if (!frame) frame = requestAnimationFrame(measure)
}

async function show(i) {
  const token = ++sequence
  const step = TOUR_STEPS[i]
  index.value = i
  ready.value = false
  rect.value = null
  cardPos.value = null
  targetEl = null
  if (step.route) await ensureRoute(step.route)
  if (token !== sequence) return
  targetEl = step.target ? await waitForTarget(step.target, token) : null
  if (token !== sequence) return
  targetEl?.scrollIntoView({ block: 'center', inline: 'nearest' })
  await nextTick()
  measure()
  // The card was measured while hidden for the first placement; settle once more.
  await nextTick()
  measure()
  ready.value = true
  card.value?.focus({ preventScroll: true })
}

function go(i) {
  if (i >= 0 && i < TOUR_STEPS.length) void show(i)
}

function next() {
  if (isLast.value) finish('completed')
  else go(index.value + 1)
}

function finish(status) {
  sequence += 1
  tour.open = false
  void recordTourResult(status)
}

function onKey(event) {
  if (event.defaultPrevented) return
  const handlers = {
    Escape: () => finish('skipped'),
    ArrowRight: next,
    ArrowLeft: () => go(index.value - 1)
  }
  const handler = handlers[event.key]
  if (!handler) return
  event.preventDefault()
  event.stopPropagation()
  handler()
}

function trapTab(event) {
  const items = [...card.value.querySelectorAll('button:not([disabled])')]
  if (!items.length) return event.preventDefault()
  const first = items[0]
  const last = items[items.length - 1]
  const active = document.activeElement
  if (event.shiftKey && (active === first || active === card.value)) {
    event.preventDefault()
    last.focus()
  } else if (!event.shiftKey && active === last) {
    event.preventDefault()
    first.focus()
  }
}

function attach() {
  window.addEventListener('keydown', onKey, true)
  window.addEventListener('resize', schedule)
  window.addEventListener('scroll', schedule, true)
}

function detach() {
  window.removeEventListener('keydown', onKey, true)
  window.removeEventListener('resize', schedule)
  window.removeEventListener('scroll', schedule, true)
  if (frame) cancelAnimationFrame(frame)
  frame = 0
}

watch(() => tour.open, (open) => {
  if (open) {
    opener = document.activeElement
    attach()
    void show(tour.startAt)
    return
  }
  detach()
  const back = opener
  opener = null
  void nextTick(() => focusFirstUsable(back))
})

onBeforeUnmount(() => {
  sequence += 1
  detach()
})
</script>

<style scoped>
.guided-tour {
  position: fixed;
  inset: 0;
  z-index: calc(var(--anth-z-toast, 600) + 10);
}

.guided-tour__dim {
  position: absolute;
  inset: 0;
  background: rgba(30, 26, 22, 0.55);
}

/* The cut-out is the shadow of the highlight box. */
.guided-tour__spot {
  position: fixed;
  border-radius: 12px;
  box-shadow: 0 0 0 9999px rgba(30, 26, 22, 0.55), 0 0 0 2px var(--accent-mustard, #ffc21a);
  pointer-events: none;
  transition: left 0.25s ease, top 0.25s ease, width 0.25s ease, height 0.25s ease;
}

.guided-tour__card {
  position: fixed;
  width: min(360px, calc(100vw - 24px));
  max-height: calc(100vh - 24px);
  overflow-y: auto;
  box-sizing: border-box;
  padding: var(--anth-space-4, 16px) var(--anth-space-5, 20px);
  border: 1px solid var(--border-ink, #1e1a16);
  border-radius: 12px;
  background: var(--anth-surface-raised, #fffdf8);
  color: var(--anth-ink, #1e1a16);
  box-shadow: 0 12px 32px rgba(30, 26, 22, 0.28);
  opacity: 0;
  outline: none;
}

.guided-tour__card.is-ready {
  opacity: 1;
  transition: left 0.25s ease, top 0.25s ease, opacity 0.15s ease;
}

.guided-tour__card.is-centered {
  left: 50%;
  top: 50%;
  transform: translate(-50%, -50%);
}

.guided-tour__head {
  display: flex;
  align-items: center;
  gap: var(--anth-space-3, 12px);
}

.guided-tour__back {
  flex: none;
  min-width: 32px;
  padding: 0;
}

.guided-tour__eyebrow {
  display: flex;
  flex: 1;
  justify-content: space-between;
  gap: var(--anth-space-2, 8px);
  margin: 0;
  font-size: var(--anth-text-small-size, 13px);
  color: var(--anth-ink-muted, #6b6258);
}

.guided-tour__title {
  margin: var(--anth-space-2, 8px) 0 var(--anth-space-1, 4px);
  font-family: var(--anth-font-serif, inherit);
  font-size: 18px;
}

.guided-tour__body {
  margin: 0;
  line-height: 1.6;
}

.guided-tour__chapters {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 6px;
  margin-top: var(--anth-space-3, 12px);
}

.guided-tour__chapters-label {
  width: 100%;
  font-size: var(--anth-text-small-size, 13px);
  color: var(--anth-ink-muted, #6b6258);
}

.guided-tour__chip {
  min-height: 28px;
  padding: 0 12px;
  border: 1px solid var(--border-ink, #1e1a16);
  border-radius: var(--radius-pill, 999px);
  background: transparent;
  color: inherit;
  font: inherit;
  font-size: var(--anth-text-small-size, 13px);
  cursor: pointer;
}

.guided-tour__chip:hover {
  background: var(--accent-mustard, #ffc21a);
}

.guided-tour__chip:focus-visible {
  outline: 2px solid var(--accent-sky, #2aa8f2);
  outline-offset: 2px;
}

.guided-tour__dots {
  display: flex;
  justify-content: center;
  gap: 6px;
  margin-top: var(--anth-space-3, 12px);
}

.guided-tour__dot {
  width: 6px;
  height: 6px;
  border-radius: var(--radius-pill, 999px);
  background: var(--anth-ink-muted, #6b6258);
  opacity: 0.35;
}

.guided-tour__dot.is-current {
  width: 16px;
  opacity: 1;
}

.guided-tour__actions {
  display: flex;
  flex-wrap: wrap;
  justify-content: flex-end;
  align-items: center;
  gap: var(--anth-space-2, 8px);
  margin-top: var(--anth-space-4, 16px);
}

.guided-tour__spacer {
  flex: 1;
}

@media (max-width: 640px), (pointer: coarse) {
  .guided-tour__back,
  .guided-tour__actions .btn,
  .guided-tour__chip {
    min-height: 40px;
  }

  .guided-tour__back {
    min-width: 40px;
  }
}

@media (prefers-reduced-motion: reduce) {
  .guided-tour__spot,
  .guided-tour__card.is-ready {
    transition: none;
  }
}
</style>
