<script setup>
import { t } from '../../../i18n/index.js'
import { nextTick, useId } from 'vue'

const props = defineProps({
  modelValue: { type: String, default: 'annotations' },
  counts: { type: Object, default: () => ({}) }
})
const emit = defineEmits(['update:modelValue'])
const id = useId()
const tabs = [
  { key: 'annotations', get label() { return t('writing.corrections') } },
  { key: 'synonyms', get label() { return t('writing.synonyms') } },
  { key: 'upgrades', get label() { return t('writing.vocabulary-upgrades') } },
  { key: 'topics', get label() { return t('writing.topic-collocations') } }
]
const buttons = new Map()

function setButton(key, element) {
  if (element) buttons.set(key, element)
  else buttons.delete(key)
}

async function onTabKeydown(event, index) {
  const last = tabs.length - 1
  const moves = {
    ArrowLeft: (index + last) % tabs.length,
    ArrowRight: (index + 1) % tabs.length,
    Home: 0,
    End: last
  }
  if (!Object.hasOwn(moves, event.key)) return
  event.preventDefault()
  const key = tabs[moves[event.key]].key
  emit('update:modelValue', key)
  await nextTick()
  buttons.get(key)?.focus()
}
</script>

<template>
  <div class="writing-insights">
    <div class="insight-tabs" role="tablist" :aria-label="t('writing.writing-feedback')">
      <button
        v-for="(tab, index) in tabs"
        :id="`${id}-tab-${tab.key}`"
        :key="tab.key"
        :ref="element => setButton(tab.key, element)"
        type="button"
        role="tab"
        :aria-controls="`${id}-panel-${tab.key}`"
        :aria-selected="tab.key === props.modelValue"
        :tabindex="tab.key === props.modelValue ? 0 : -1"
        @click="emit('update:modelValue', tab.key)"
        @keydown="onTabKeydown($event, index)"
      >{{ tab.label }} <span class="t-num">{{ counts[tab.key] ?? 0 }}</span></button>
    </div>
    <div
      v-for="tab in tabs"
      v-show="tab.key === props.modelValue"
      :id="`${id}-panel-${tab.key}`"
      :key="tab.key"
      class="insight-panel"
      role="tabpanel"
      :aria-labelledby="`${id}-tab-${tab.key}`"
      tabindex="0"
    >
      <slot v-if="tab.key === props.modelValue" :name="tab.key" />
    </div>
  </div>
</template>

<style scoped>
.insight-tabs {
  display: flex;
  gap: var(--anth-space-1);
  overflow-x: auto;
  border-bottom: 1px solid var(--anth-rule);
}

.insight-tabs button {
  flex: 1 0 auto;
  min-height: var(--anth-space-8);
  padding: var(--anth-space-1) var(--anth-space-2);
  border: 0;
  border-bottom: 2px solid transparent;
  background: none;
  color: var(--anth-ink-muted);
  font: inherit;
  white-space: nowrap;
  cursor: pointer;
}

.insight-tabs [aria-selected='true'] {
  border-bottom-color: var(--anth-accent);
  color: var(--anth-ink);
  font-weight: var(--anth-weight-semibold);
}

.insight-tabs button:focus-visible,
.insight-panel:focus-visible {
  outline: 2px solid var(--anth-accent);
  outline-offset: -2px;
}

.insight-panel {
  min-width: 0;
  padding-block-start: var(--anth-space-3);
}

@media (pointer: coarse), (max-width: 640px) {
  .insight-tabs button { min-height: var(--anth-touch-target, 44px); }
}
</style>
