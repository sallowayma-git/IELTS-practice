<template>
  <section v-for="group in groups" :key="group.key" class="cl-group" :data-group="group.key">
    <header class="cl-group__head">
      <button type="button" class="cl-group__toggle" :aria-expanded="!folded.has(group.key)" @click="fold(group.key)">
        <ChecklistIcon name="right" />
        <span>{{ groupName(group.key) }}</span>
        <span class="cl-count t-num">{{ group.rows.filter((row) => !row.depth).length }}</span>
      </button>
      <button v-if="group.key === 'overdue'" type="button" class="cl-link" data-postpone @click="store.run({ kind: 'postponeOverdue' })">{{ t('checklist.postpone') }}</button>
    </header>
    <div v-show="!folded.has(group.key)">
      <TaskRow v-for="row in group.rows" :key="row.task.id" :row="row" :selected="row.task.id === selectedId"
        :show-list="showList" @select="$emit('select', $event)" />
    </div>
  </section>
</template>

<script setup>
import { reactive } from 'vue'
import { t, formatUiDate } from '@/i18n/index.js'
import { dayText } from '../taskText.js'
import { useChecklist } from '../useChecklist.js'
import ChecklistIcon from './ChecklistIcon.vue'
import TaskRow from './TaskRow.vue'

defineProps({
  groups: { type: Array, required: true },
  selectedId: { type: String, default: '' },
  showList: { type: Boolean, default: true }
})
defineEmits(['select'])

const store = useChecklist()
const folded = reactive(new Set())
const fold = (key) => { if (!folded.delete(key)) folded.add(key) }
const NAMED = ['overdue', 'today', 'open', 'closed']

function groupName(key) {
  if (NAMED.includes(key)) return t(`checklist.group-${key}`)
  return `${dayText(key, store.today)} · ${formatUiDate(`${key}T12:00:00`, { weekday: 'short' })}`
}
</script>
