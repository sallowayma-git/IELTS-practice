<template>
  <div class="tree-heading">
    <h3>{{ t('reading.syntax-tree') }}</h3>
    <div
      class="pan-handle" :class="{ 'is-panning': pan }" tabindex="0" role="group"
      :aria-label="t('reading.pan-syntax-tree')" :title="t('reading.pan-syntax-tree')"
      aria-keyshortcuts="ArrowLeft ArrowRight ArrowUp ArrowDown Home"
      @pointerdown="startPan" @pointermove="movePan" @pointerup="stopPan"
      @pointercancel="stopPan" @lostpointercapture="stopPan" @keydown="panByKey"
    />
  </div>
  <div ref="viewport" class="viewport">
    <div ref="canvas" class="canvas">
      <SentenceDiagramItem
        :item="diagram" :text="text" :gist="gist" :active-node-id="activeNodeId" @activate="$emit('activate', $event)"
      />
      <svg class="edges" :width="size.width" :height="size.height" aria-hidden="true">
        <defs>
          <marker id="tree-arrow" viewBox="0 0 10 10" refX="9" refY="5" markerWidth="7" markerHeight="7" orient="auto"><path d="M0 0L10 5L0 10z" class="head" /></marker>
          <marker id="tree-arrow-active" viewBox="0 0 10 10" refX="9" refY="5" markerWidth="7" markerHeight="7" orient="auto"><path d="M0 0L10 5L0 10z" class="head on" /></marker>
        </defs>
        <g v-for="edge in edges" :key="edge.to" :class="{ on: edge.to === activeNodeId }">
          <path :d="edge.d" :stroke-dasharray="edge.dashed ? '5 4' : null" :marker-end="`url(#tree-arrow${edge.to === activeNodeId ? '-active' : ''})`" />
          <rect :x="edge.lx - edge.lw / 2" :y="edge.ly - 9" :width="edge.lw" height="18" rx="9" />
          <text :x="edge.lx" :y="edge.ly + 4" text-anchor="middle">{{ edge.label }}</text>
        </g>
      </svg>
    </div>
  </div>
</template>

<script setup>
import { computed, nextTick, onBeforeUnmount, onMounted, reactive, ref, shallowRef, watch } from 'vue'
import { t } from '@/i18n/index.js'
import SentenceDiagramItem from './SentenceDiagramItem.vue'
import { buildDiagram } from '../sentenceAnalysis'

const props = defineProps({
  text: { type: String, required: true },
  gist: { type: String, default: '' },
  children: { type: Map, required: true },
  activeNodeId: { type: String, default: null }
})
defineEmits(['activate'])

const viewport = ref(null)
const canvas = ref(null)
const pan = shallowRef(null)
const edges = ref([])
const size = reactive({ width: 0, height: 0 })
const diagram = computed(() => buildDiagram(props.children))
let observer = null

function startPan(event) {
  if (!event.isPrimary || event.button !== 0 || pan.value) return
  event.currentTarget.setPointerCapture(event.pointerId)
  pan.value = {
    id: event.pointerId,
    x: event.clientX,
    y: event.clientY,
    left: viewport.value.scrollLeft,
    top: viewport.value.scrollTop
  }
}

function movePan(event) {
  const start = pan.value
  if (start?.id !== event.pointerId) return
  viewport.value.scrollTo(start.left + start.x - event.clientX, start.top + start.y - event.clientY)
}

function stopPan(event) {
  if (pan.value?.id === event.pointerId) pan.value = null
}

const PAN_STEP = 48
const PAN_KEYS = {
  ArrowLeft: [-PAN_STEP, 0],
  ArrowRight: [PAN_STEP, 0],
  ArrowUp: [0, -PAN_STEP],
  ArrowDown: [0, PAN_STEP]
}

function panByKey(event) {
  if (event.altKey || event.ctrlKey || event.metaKey || event.shiftKey) return
  const delta = PAN_KEYS[event.key]
  if (!delta && event.key !== 'Home') return
  event.preventDefault()
  if (delta) viewport.value.scrollBy(...delta)
  else viewport.value.scrollTo(0, 0)
}

function relativeRect(element, origin) {
  const rect = element.getBoundingClientRect()
  return { left: rect.left - origin.left, right: rect.right - origin.left, top: rect.top - origin.top, bottom: rect.bottom - origin.top }
}

// Horizontal when the target sits beside the source (spine), vertical when it hangs below.
function edgePath(from, to) {
  const sideways = to.top < from.bottom - 2
  const [sx, sy, tx, ty] = sideways
    ? [from.right, (from.top + from.bottom) / 2, to.left, (to.top + to.bottom) / 2]
    : [(from.left + from.right) / 2, from.bottom, (to.left + to.right) / 2, to.top]
  const bend = Math.max(12, (sideways ? tx - sx : ty - sy) / 2)
  const d = sideways ? `M${sx} ${sy}C${sx + bend} ${sy} ${tx - bend} ${ty} ${tx} ${ty}` : `M${sx} ${sy}C${sx} ${sy + bend} ${tx} ${ty - bend} ${tx} ${ty}`
  return { d, lx: (sx + tx) / 2, ly: (sy + ty) / 2 }
}

function measure() {
  const root = canvas.value
  if (!root) return
  const origin = root.getBoundingClientRect()
  size.width = Math.ceil(origin.width)
  size.height = Math.ceil(origin.height)
  edges.value = [...root.querySelectorAll('[data-edge-from]')].flatMap(target => {
    const source = root.querySelector(`[data-node-id="${CSS.escape(target.dataset.edgeFrom)}"]`)
    if (!source) return []
    const label = target.dataset.edgeLabel
    return [{
      ...edgePath(relativeRect(source, origin), relativeRect(target, origin)),
      to: target.dataset.nodeId, label, lw: label.length * 12 + 14, dashed: !!target.dataset.edgeDashed
    }]
  })
}

onMounted(() => {
  observer = new ResizeObserver(measure)
  observer.observe(canvas.value)
  measure()
  document.fonts?.ready.then(measure)
})
onBeforeUnmount(() => observer?.disconnect())
watch(diagram, () => nextTick(measure))
</script>

<style scoped>
.tree-heading {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: .5rem;
  margin: .75rem 0 .3rem;
}
.tree-heading h3 { margin: 0; font-family: var(--anth-font-serif); }
.pan-handle {
  display: grid;
  flex: none;
  place-items: center;
  width: 44px;
  height: 44px;
  border-radius: 50%;
  cursor: grab;
  touch-action: none;
  user-select: none;
}
.pan-handle::before, .pan-handle::after { content: ''; grid-area: 1 / 1; border-radius: 50%; }
.pan-handle::before {
  width: 28px;
  height: 28px;
  border: 1px solid var(--anth-ink-faint);
  background: var(--anth-ink-soft);
  box-shadow: inset 0 0 0 3px var(--anth-surface-raised);
}
.pan-handle::after { width: 8px; height: 8px; background: #fff; }
.pan-handle:focus-visible { outline: 2px solid var(--anth-accent); outline-offset: -2px; }
.pan-handle.is-panning { cursor: grabbing; }
.pan-handle.is-panning::before { background: var(--anth-accent-strong); }
.viewport { max-height: min(55vh, 28rem); overflow: auto; padding-bottom: .5rem; }
.canvas { position: relative; width: max-content; min-width: 100%; padding: .4rem .2rem 1rem; box-sizing: border-box; }
.edges { position: absolute; inset: 0; pointer-events: none; overflow: visible; }
.edges path { fill: none; stroke: var(--anth-ink-faint); stroke-width: 1.4; }
.edges .head { fill: var(--anth-ink-faint); }
.edges .head.on { fill: var(--anth-accent); }
.edges rect { fill: var(--anth-surface); stroke: var(--anth-rule); }
.edges text { fill: var(--anth-ink-faint); font-size: 11px; }
.edges .on path { stroke: var(--anth-accent); stroke-width: 2; }
.edges .on rect { stroke: var(--anth-accent); fill: var(--anth-accent-soft); }
.edges .on text { fill: var(--anth-ink); }
</style>
