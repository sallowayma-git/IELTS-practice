<template>
  <p v-if="parent === null" class="tree-root">{{ gist }}</p>
  <ul v-if="branches.length" class="branches">
    <li v-for="node in branches" :key="node.id" :class="{ modifier: !isMainBranch(node) }">
      <div class="relation">{{ node.rel }}</div>
      <div
        class="tree-card" :class="{ active: activeNodeId === node.id }" :data-node-id="node.id"
        tabindex="0"
        @pointerenter="$emit('activate', node.id)" @pointerleave="$emit('activate', null)"
        @focus="$emit('activate', node.id)" @blur="$emit('activate', null)"
      >
        <strong>{{ roleLabel(node.role) }}</strong> · {{ text.slice(node.start, node.end) }} → {{ node.zh }}
        <span v-for="tag in node.tags" :key="tag" class="tag">{{ tagLabel(tag) }}</span>
      </div>
      <SentenceTree :text="text" :children="children" :parent="node.id" :active-node-id="activeNodeId" @activate="$emit('activate', $event)" />
    </li>
  </ul>
</template>

<script setup>
import { computed } from 'vue'
import { isMainBranch, roleLabel, tagLabel } from '../sentenceAnalysis'

const props = defineProps({
  text: { type: String, required: true },
  gist: { type: String, default: '' },
  children: { type: Map, required: true },
  parent: { type: String, default: null },
  activeNodeId: { type: String, default: null }
})
defineEmits(['activate'])
const branches = computed(() => props.children.get(props.parent) || [])
</script>

<style scoped>
.tree-root, .tree-card { padding: .55rem .75rem; border: 1px solid var(--anth-rule); border-radius: var(--anth-radius-md); background: var(--anth-surface-raised); }
.tree-root { margin: 0; font-weight: 600; }
.branches { margin: 0; padding-left: .55rem; list-style: none; }
.branches > li { position: relative; padding: .35rem 0 .4rem .85rem; border-inline-start: 1px solid var(--anth-rule-strong); }
.branches > li::before { content: ''; position: absolute; top: 1rem; left: 0; width: .65rem; border-top: 1px solid var(--anth-rule-strong); }
.branches > .modifier, .branches > .modifier::before { border-style: dashed; }
.relation { font-size: var(--anth-text-xs); color: var(--anth-ink-faint); margin-bottom: .2rem; }
.active { background: var(--anth-accent-soft); outline: 1px solid var(--anth-accent); }
.tag { display: inline-block; margin-inline-start: .35em; padding: .1em .5em; border-radius: 999px; background: var(--anth-surface-sunken); font-size: var(--anth-text-xs); }
</style>
