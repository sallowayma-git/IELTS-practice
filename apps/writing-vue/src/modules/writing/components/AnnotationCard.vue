<script setup>
import { computed } from 'vue'

const props = defineProps({
  item: { type: Object, required: true },
  cardId: { type: String, required: true },
  kindLabel: { type: String, required: true },
  active: Boolean
})
const emit = defineEmits(['select', 'copy'])

const badge = computed(() => {
  if (props.item.polarity === 'good') return { text: '写得好', tone: 'success' }
  if (props.item.severity === 'error') return { text: '错误', tone: 'danger' }
  return { text: '可以更好', tone: 'warning' }
})
</script>

<template>
  <article :id="cardId" class="card feedback-card" :class="{ 'is-active': active }" tabindex="-1">
    <header class="feedback-header">
      <span class="tag tag-neutral">{{ kindLabel }}</span>
      <span class="tag" :class="`tag-${badge.tone}`">{{ badge.text }}</span>
    </header>
    <button type="button" class="btn btn-link quote-link" lang="en" @click="emit('select', item)">
      {{ item.quote }}
    </button>
    <p>{{ item.note }}</p>
    <div v-if="item.fix" class="feedback-fix">
      <p lang="en">{{ item.fix }}</p>
      <button type="button" class="btn btn-sm btn-secondary" @click="emit('copy', item.fix)">复制改法</button>
    </div>
  </article>
</template>

<style scoped>
.feedback-card.is-active { border-color: var(--anth-accent); }
.feedback-header,
.feedback-fix {
  display: flex;
  align-items: baseline;
  flex-wrap: wrap;
  gap: var(--anth-space-2);
}
.feedback-card p { margin-block: var(--anth-space-2); }
.feedback-fix > p { flex: 1 1 12ch; }
.quote-link {
  display: inline;
  margin-top: var(--anth-space-2);
  padding: 0;
  max-width: 100%;
  text-align: start;
  white-space: normal;
}
</style>
