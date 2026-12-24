<template>
  <!-- Selection toolbar over the passage: mirrors #selbar (Note / Remove /
       Highlight). mousedown is swallowed so the text selection survives; pointerdown
       holds the bar open, which also covers touch (no mouse events until release). -->
  <div
    id="selbar"
    ref="barEl"
    :class="{ 'is-open': visible, 'is-above': Boolean(position.isAbove) }"
    :style="barStyle"
    :data-tapped="position.tablet?.tapped"
    @mousedown.prevent
    @pointerdown="$emit('hold', true)"
    @pointerup="release"
    @pointercancel="release"
  >
    <button type="button" id="btnNote" data-role="note" @click="$emit('note')">Note</button>
    <!-- Remove only applies when the selection covers an existing highlight/note. -->
    <button v-if="canRemove" type="button" id="btnUH" data-role="remove-highlight" @click="$emit('remove')">Remove</button>
    <button type="button" id="btnHL" data-role="highlight" @click="$emit('highlight')">Highlight</button>
    <button v-if="canLookup" type="button" data-role="lookup" @click="$emit('lookup')">{{ t('listening.look-up-words') }}</button>
    <button v-if="canAnalyzeSentence" type="button" data-role="sentence-analysis" @click="$emit('sentence-analysis')">{{ t('reading.sentence-analysis') }}</button>
    <button
      v-if="canAskCoach"
      type="button"
      id="btnAskCoach"
      data-role="ask-coach"
      @click="$emit('ask-coach')"
    >问教练</button>
  </div>
</template>

<script setup>
import { t } from '../../../i18n/index.js'
import { computed, ref, watch } from 'vue'

const props = defineProps({
  visible: { type: Boolean, default: false },
  position: { type: Object, default: () => ({}) },
  canRemove: { type: Boolean, default: false },
  canLookup: { type: Boolean, default: false },
  canAskCoach: { type: Boolean, default: false },
  canAnalyzeSentence: { type: Boolean, default: false }
})

// A touch tap delivers its trailing selectionchange and click after pointerup, so
// the hold outlives the release; a mouse releases at once.
const TOUCH_RELEASE_MS = 400
function release(event) {
  if (event.pointerType === 'mouse') return emit('hold', false)
  setTimeout(() => emit('hold', false), TOUCH_RELEASE_MS)
}

const barEl = ref(null)
const measured = ref(null) // { left, arrowX } in viewport px, derived from the real bar width

// position carries isAbove (class binding) and centerX (selection centre, viewport px);
// only top/left are CSS. Once measured, left/arrow follow centerX; before that the
// composable's rough left is used.
const barStyle = computed(() => {
  const { isAbove: _isAbove, centerX: _centerX, tablet: _tablet, ...style } = props.position
  if (!measured.value) return style
  return {
    ...style,
    left: `${measured.value.left}px`,
    '--selbar-arrow-x': `${measured.value.arrowX}px`
  }
})

const ARROW_EDGE_INSET = 10
const VIEWPORT_MARGIN = 8

function measureBar() {
  const el = barEl.value
  const centerX = props.position.centerX
  if (!el || !props.visible || !Number.isFinite(centerX)) return
  // Width can be squeezed by the current left (fixed + shrink-to-fit); measure from 0.
  const prevLeft = el.style.left
  el.style.left = '0px'
  const width = el.offsetWidth
  el.style.left = prevLeft
  if (!width) return
  // The tablet passes the visual viewport, which can be narrower and offset when zoomed.
  const { left: viewLeft = 0, width: viewWidth = window.innerWidth } = props.position.tablet?.bounds || {}
  const minLeft = viewLeft + VIEWPORT_MARGIN
  const maxLeft = Math.max(minLeft, viewLeft + viewWidth - width - VIEWPORT_MARGIN)
  const left = Math.min(Math.max(centerX - width / 2, minLeft), maxLeft)
  const arrowX = Math.min(Math.max(centerX - left, ARROW_EDGE_INSET), Math.max(ARROW_EDGE_INSET, width - ARROW_EDGE_INSET))
  measured.value = { left: Math.round(left), arrowX: Math.round(arrowX) }
}

watch(
  () => [
    props.visible, props.position.centerX, props.position.top, props.position.isAbove,
    props.canRemove, props.canLookup, props.canAskCoach, props.canAnalyzeSentence
  ],
  measureBar,
  { flush: 'post', immediate: true }
)

const emit = defineEmits(['hold', 'note', 'remove', 'highlight', 'lookup', 'ask-coach', 'sentence-analysis'])
</script>
