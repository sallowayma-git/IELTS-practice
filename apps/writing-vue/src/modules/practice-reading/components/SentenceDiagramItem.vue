<template>
  <div class="unit">
    <div v-if="item.family" class="frame" :class="[item.family, { 'diagram-node': id !== null, active: isActive }]" v-bind="edgeAttrs">
      <div
        class="tab" :tabindex="item.node ? 0 : -1" v-bind="hover"
      >
        <strong>{{ frameTitle(item) }}</strong>
        <span v-if="item.node">{{ item.node.zh }}</span>
        <span v-else-if="gist">{{ gist }}</span>
      </div>
      <div class="row">
        <SentenceDiagramItem
          v-for="column in item.columns" :key="column.node.id" :item="column" :text="text"
          :active-node-id="activeNodeId" @activate="$emit('activate', $event)"
        />
      </div>
    </div>
    <div v-else class="box diagram-node" :class="{ active: isActive }" tabindex="0" v-bind="{ ...edgeAttrs, ...hover }">
      <div class="line"><strong>{{ roleLabel(item.node.role) }}</strong>: <span lang="en">{{ text.slice(item.node.start, item.node.end) }}</span></div>
      <div class="zh">({{ item.node.zh }})</div>
      <div v-if="item.node.tags.length" class="tags">
        <span v-for="tag in item.node.tags" :key="tag" class="tag">{{ tagLabel(tag) }}</span>
      </div>
    </div>
    <div v-if="item.below.length" class="below">
      <SentenceDiagramItem
        v-for="child in item.below" :key="child.node.id" :item="child" :text="text"
        :active-node-id="activeNodeId" @activate="$emit('activate', $event)"
      />
    </div>
  </div>
</template>

<script setup>
import { computed } from 'vue'
import { frameTitle, roleLabel, tagLabel } from '../sentenceAnalysis'

const props = defineProps({
  item: { type: Object, required: true },
  text: { type: String, required: true },
  gist: { type: String, default: '' },
  activeNodeId: { type: String, default: null }
})
const emit = defineEmits(['activate'])
const id = computed(() => props.item.node?.id ?? null)
const isActive = computed(() => id.value !== null && props.activeNodeId === id.value)
const edgeAttrs = computed(() => id.value === null ? {} : {
  'data-node-id': id.value, 'data-edge-from': props.item.from ?? undefined,
  'data-edge-label': props.item.label, 'data-edge-dashed': props.item.dashed ? '1' : undefined
})
const hover = {
  onPointerenter: () => emit('activate', id.value), onPointerleave: () => emit('activate', null),
  onFocus: () => emit('activate', id.value), onBlur: () => emit('activate', null)
}
</script>

<style scoped>
.unit { display: flex; flex-direction: column; align-items: center; gap: 2.4rem; }
.row, .below { display: flex; align-items: flex-start; gap: 3rem; }
.below { gap: 1.4rem; }
.frame { display: flex; flex-direction: column; align-items: flex-start; padding: .4rem .9rem .9rem; border: 1px solid var(--anth-rule-strong); border-radius: var(--anth-radius-md); background: var(--anth-surface-sunken); }
.frame.sub { background: var(--anth-warning-soft); }
.frame.clause { background: var(--anth-info-soft); }
.frame.nonfinite { background: var(--anth-success-soft); }
.frame > .row { padding-top: 1.1rem; }
.tab {
  display: inline-flex; flex-direction: column; margin: -.4rem 0 0 -.9rem; padding: .25rem .9rem .3rem .7rem;
  max-width: 18rem; border: 1px solid var(--anth-rule-strong); border-top: 0; border-left: 0;
  border-radius: 0 0 var(--anth-radius-md) 0; background: var(--anth-surface-raised); font-size: var(--anth-text-xs);
}
.tab span { color: var(--anth-ink-faint); }
.box {
  box-sizing: border-box; min-width: 7rem; max-width: 14rem; padding: .45rem .7rem; text-align: left;
  border: 1px solid var(--anth-rule-strong); border-radius: var(--anth-radius-md); background: var(--anth-surface-raised);
  box-shadow: 3px 3px 0 var(--anth-rule); font-size: var(--anth-text-sm);
}
.zh { color: var(--anth-ink-faint); font-size: var(--anth-text-xs); }
.tags { display: flex; flex-wrap: wrap; gap: .25rem; margin-top: .25rem; }
.tag { padding: .05em .5em; border-radius: 999px; background: var(--anth-surface-sunken); font-size: var(--anth-text-xs); }
.box.active, .frame.active > .tab { background: var(--anth-accent-soft); outline: 2px solid var(--anth-accent); }
</style>
