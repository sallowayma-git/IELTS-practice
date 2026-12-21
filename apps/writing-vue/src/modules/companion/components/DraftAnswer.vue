<template>
  <article class="co-answer is-streaming" aria-live="polite" aria-busy="true">
    <header class="co-answer__head">
      <NinaSeal :name="name" :size="24" />
      <span class="co-answer__name">{{ name }}</span>
    </header>
    <template v-for="(segment, index) in draft.segments" :key="index">
      <MarkdownView v-if="segment.type === 'text'" :source="segment.text" />
      <ToolLine v-else :step="segment" />
    </template>
    <p v-if="waiting" class="co-answer__thinking">{{ t('companion.thinking') }}<span class="co-dots" aria-hidden="true"></span></p>
    <AddedTasksCard v-if="draft.scheduleEdits.length" :edits="draft.scheduleEdits" />
    <GoalEditCard v-if="draft.goalEdit" :edit="draft.goalEdit" />
    <CoachMemoryCard v-if="draft.memoryCard" variant="paper" :card="{ ...draft.memoryCard, busy: true }" :name="name" />
  </article>
</template>

<script setup>
import { computed } from 'vue'
import { t } from '@/i18n/index.js'
import AddedTasksCard from './AddedTasksCard.vue'
import GoalEditCard from './GoalEditCard.vue'
import CoachMemoryCard from '../../coach-core/CoachMemoryCard.vue'
import MarkdownView from '../../coach-core/MarkdownView.vue'
import NinaSeal from './NinaSeal.vue'
import ToolLine from './ToolLine.vue'

const props = defineProps({
  draft: { type: Object, required: true },
  name: { type: String, default: '' }
})

// Nothing visibly moving: no text yet, or only finished tool lines.
const waiting = computed(() => {
  const last = props.draft.segments.at(-1)
  return !last || (last.type === 'tool' && last.state !== 'running')
})
</script>
