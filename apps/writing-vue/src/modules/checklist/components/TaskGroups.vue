<template>
  <div ref="root" class="cl-groups" @pointerdown="onPointerdown" @dragstart.prevent>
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
        :class="{ 'is-dragged': held(row), 'is-host': drag?.hostId === row.task.id }"
        :show-list="showList" @select="$emit('select', $event)" />
    </div>
  </section>
  <Teleport v-if="drag" to="body">
    <div class="atlas-paper cl-drag" aria-hidden="true">
      <i v-if="drag.line" class="cl-drag__line" :class="{ 'is-child': drag.depth }" :style="box(drag.line)"></i>
      <div class="cl-drag__copy" :style="{ ...box(drag), transform: `translateX(${drag.lean}px)` }">
        <TaskRow :row="{ task: drag.row.task, depth: 0, parent: null }" :show-list="showList" />
      </div>
    </div>
  </Teleport>
  </div>
</template>

<script setup>
import { reactive, ref } from 'vue'
import { t, formatUiDate } from '@/i18n/index.js'
import { dayText } from '../taskText.js'
import { useChecklist } from '../useChecklist.js'
import { useTaskDrag } from '../useTaskDrag.js'
import ChecklistIcon from './ChecklistIcon.vue'
import TaskRow from './TaskRow.vue'

const props = defineProps({
  groups: { type: Array, required: true },
  view: { type: String, required: true },
  selectedId: { type: String, default: '' },
  showList: { type: Boolean, default: true }
})
defineEmits(['select'])

const store = useChecklist()
const root = ref(null)
const { drag, onPointerdown } = useTaskDrag({
  root, groups: () => props.groups, view: () => props.view, today: () => store.today, move: store.run
})
const box = ({ left, top, width }) => ({ left: `${left}px`, top: `${top}px`, width: `${width}px` })
/** The task being dragged, and the subtasks that travel with it. */
const held = (row) => {
  const id = drag.value?.row.task.id
  return Boolean(id) && (row.task.id === id || (row.depth === 1 && row.task.parentId === id))
}
const folded = reactive(new Set())
const fold = (key) => { if (!folded.delete(key)) folded.add(key) }
const NAMED = ['overdue', 'today', 'open', 'closed']

function groupName(key) {
  if (NAMED.includes(key)) return t(`checklist.group-${key}`)
  return `${dayText(key, store.today)} · ${formatUiDate(`${key}T12:00:00`, { weekday: 'short' })}`
}
</script>
