<script setup>
import { computed, onBeforeUnmount, onMounted, ref } from 'vue'
import { readEssaySelection } from '@/modules/writing/essaySelection.js'
import { isUtf16Boundary } from '@/utils/evaluation-result.js'

const props = defineProps({
  essay: { type: String, required: true },
  marks: { type: Array, default: () => [] },
  activeMarkId: { type: [String, Number], default: null }
})

const emit = defineEmits(['select', 'selection'])
const essayRoot = ref(null)
const buttons = new Map()

function isValidMark(mark) {
  return mark &&
    ((typeof mark.id === 'string' && mark.id.length > 0) || Number.isSafeInteger(mark.id)) &&
    typeof mark.cardId === 'string' && mark.cardId.length > 0 && !/\s/.test(mark.cardId) &&
    Number.isInteger(mark.start) && Number.isInteger(mark.end) &&
    mark.start >= 0 && mark.start < mark.end && mark.end <= props.essay.length &&
    isUtf16Boundary(props.essay, mark.start) && isUtf16Boundary(props.essay, mark.end)
}

const segments = computed(() => {
  const sorted = props.marks.filter(isValidMark).sort((a, b) => a.start - b.start)
  const active = sorted.find(mark => mark.id === props.activeMarkId)
  const rendered = []
  const seen = new Set()
  let cursor = 0
  for (const mark of sorted) {
    if (mark.start < cursor || seen.has(mark.id)) continue
    if (active && mark !== active && mark.start < active.end && active.start < mark.end) continue
    if (mark.start > cursor) {
      rendered.push({ key: `text-${cursor}`, text: props.essay.slice(cursor, mark.start) })
    }
    rendered.push({ key: `mark-${typeof mark.id}-${mark.id}`, text: props.essay.slice(mark.start, mark.end), mark })
    seen.add(mark.id)
    cursor = mark.end
  }
  if (cursor < props.essay.length) {
    rendered.push({ key: `text-${cursor}`, text: props.essay.slice(cursor) })
  }
  return rendered
})

function setButton(id, element) {
  if (element) buttons.set(id, element)
  else buttons.delete(id)
}

function focusMark(id) {
  const button = buttons.get(id)
  if (!button) return false
  button.focus({ preventScroll: true })
  button.scrollIntoView({ block: 'nearest', inline: 'nearest' })
  return true
}

function syncSelection() {
  emit('selection', readEssaySelection(essayRoot.value, props.essay))
}

function selectMark(mark, event) {
  if (event.detail > 0 && readEssaySelection(essayRoot.value, props.essay)) return
  emit('select', mark)
}

onMounted(() => document.addEventListener('selectionchange', syncSelection))
onBeforeUnmount(() => document.removeEventListener('selectionchange', syncSelection))

defineExpose({ focusMark })
</script>

<template>
  <div ref="essayRoot" class="annotated-essay t-body-lg" lang="en" @pointerup="syncSelection"><template v-for="segment in segments" :key="segment.key"><button
    v-if="segment.mark"
    :ref="element => setButton(segment.mark.id, element)"
    class="essay-mark"
    :class="{ 'is-active': segment.mark.id === activeMarkId }"
    :data-tone="segment.mark.tone"
    :aria-controls="segment.mark.cardId"
    type="button"
    @click="selectMark(segment.mark, $event)"
  >{{ segment.text }}</button><template v-else>{{ segment.text }}</template></template></div>
</template>

<style scoped>
.annotated-essay {
  color: var(--anth-ink);
  overflow-wrap: anywhere;
  user-select: text;
  white-space: pre-wrap;
}

.essay-mark {
  appearance: none;
  display: inline;
  min-width: 0;
  min-height: 0;
  padding: 0;
  border: 0;
  border-radius: var(--anth-radius-xs);
  background: var(--anth-surface-sunken);
  color: inherit;
  font: inherit;
  line-height: inherit;
  text-align: start;
  vertical-align: baseline;
  white-space: inherit;
  user-select: text;
  cursor: pointer;
}

.essay-mark[data-tone='task'] { background: rgba(138, 100, 32, 0.16); }
.essay-mark[data-tone='coherence'] { background: rgba(61, 107, 79, 0.14); }
.essay-mark[data-tone='lexical'] { background: rgba(62, 94, 134, 0.14); }
.essay-mark[data-tone='grammar'] { background: rgba(155, 58, 50, 0.14); }
.essay-mark[data-tone='good'] { background: var(--anth-success-soft); }
.essay-mark[data-tone='topic'] { background: var(--anth-accent-soft); }

.essay-mark:is([data-tone='synonym'], [data-tone='upgrade']) {
  background: transparent;
  text-decoration: underline;
  text-underline-offset: .2em;
}

.essay-mark[data-tone='synonym'] {
  text-decoration-color: var(--anth-info);
  text-decoration-style: dashed;
}

.essay-mark[data-tone='upgrade'] {
  text-decoration-color: var(--anth-warning);
}

.essay-mark:is(.is-active, :focus-visible) {
  outline: 2px solid var(--anth-accent);
  outline-offset: 2px;
}
</style>
