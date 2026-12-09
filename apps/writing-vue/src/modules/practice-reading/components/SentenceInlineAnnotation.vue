<template>
  <template v-for="{ node, gap } in fragments" :key="node.id">{{ gap }}<span
    :data-node-id="node.id"
    :class="['sentence-inline-node', nodeFamily(node), { active: activeNodeId === node.id, marked: node.tags.some(tag => tag === 'modal' || tag === 'phrasal_verb') }]"
    :title="[node.zh, node.rel].filter(Boolean).join(' · ')"
    @pointerenter="$emit('activate', node.id)"
    @pointerleave="$emit('activate', parent)"
  >{{ brackets(node)[0] }}<SentenceInlineAnnotation
    :text="text" :children="children" :parent="node.id" :start="node.start" :end="node.end"
    :active-node-id="activeNodeId" @activate="$emit('activate', $event)"
  />{{ brackets(node)[1] }}</span></template>{{ tail }}
</template>

<script setup>
import { computed } from 'vue'
import { brackets, nodeFamily } from '../sentenceAnalysis'

const props = defineProps({
  text: { type: String, required: true },
  children: { type: Map, required: true },
  parent: { type: String, default: null },
  start: { type: Number, default: 0 },
  end: { type: Number, required: true },
  activeNodeId: { type: String, default: null }
})
defineEmits(['activate'])

const nodes = computed(() => props.children.get(props.parent) || [])
const fragments = computed(() => nodes.value.map((node, index) => ({
  node, gap: props.text.slice(nodes.value[index - 1]?.end ?? props.start, node.start)
})))
const tail = computed(() => props.text.slice(nodes.value.at(-1)?.end ?? props.start, props.end))
</script>

<style scoped>
.sentence-inline-node { border-radius: var(--anth-radius-sm, 4px); }
.main { color: var(--anth-accent-strong); }
.clause { color: var(--anth-info); }
.phrase { color: var(--anth-success); }
.active { background: var(--anth-accent-soft); outline: 1px solid var(--anth-accent); }
.marked { text-decoration: underline double; text-underline-offset: .2em; }
</style>
