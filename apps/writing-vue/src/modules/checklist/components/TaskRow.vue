<template>
  <div class="cl-row" :data-tone="list?.color" :data-study-id="task.id" :data-priority="task.priority"
    :class="{ done: closed, 'is-selected': selected, 'is-child': row.depth }" :aria-busy="pending"
    @contextmenu.prevent="readonly || store.openMenu($event, task)">
    <button class="cl-check" type="button" role="checkbox" :aria-checked="closed" :disabled="readonly || pending"
      :aria-label="t(closed ? 'checklist.reopen' : 'checklist.complete', { title: task.title })" @click="store.toggle(task)">
      <ChecklistIcon v-if="closed" :name="task.status === 'abandoned' ? 'close' : 'check'" />
    </button>
    <component :is="readonly ? 'div' : 'button'" class="cl-row__main" :type="readonly ? null : 'button'"
      :aria-current="selected ? 'true' : undefined" :disabled="pending" @click="readonly || $emit('select', task.id)">
      <span class="cl-row__title">{{ task.title }}</span>
      <span v-if="closed" class="cl-row__sub receipt">{{ receiptText(task) }}</span>
      <span v-else-if="row.parent && !row.depth" class="cl-row__sub">{{ t('checklist.part-of', { title: row.parent.title }) }}</span>
      <span v-else-if="task.why" class="cl-row__sub cl-row__why" :title="task.why">{{ task.why }}</span>
    </component>
    <span class="cl-row__meta">
      <button v-if="startable" class="cl-start" type="button" :disabled="pending" data-task-practice @click="start">{{ t('checklist.practice') }}</button>
      <span v-if="progress" class="t-num">{{ progress }}</span>
      <ChecklistIcon v-if="task.pinned" name="pin" role="img" :aria-label="t('checklist.pinned')" />
      <span v-if="showList && !row.depth" class="cl-row__list"><i class="cl-dot" aria-hidden="true"></i>{{ store.listName(task.listId) }}</span>
      <span v-if="task.repeat" class="cl-row__repeat" :title="repeatText(task.repeat)"><ChecklistIcon name="repeat" role="img" :aria-label="repeatText(task.repeat)" /></span>
      <time v-if="task.dueDate" :datetime="task.dueDate" :class="{ 'is-late': late, 'is-today': task.dueDate === store.today }">{{ whenText(task, store.today) }}</time>
    </span>
    <button v-if="!readonly" class="cl-more" type="button" aria-haspopup="menu" :disabled="pending"
      :aria-label="t('checklist.more', { title: task.title })" @click="store.openMenu($event, task)"><ChecklistIcon name="more" /></button>
  </div>
</template>

<script setup>
import { computed } from 'vue'
import { useRouter } from 'vue-router'
import { t } from '@/i18n/index.js'
import { PRACTICE_LISTS, subtasksOf } from '../checklistCore.js'
import { receiptText, repeatText, whenText } from '../taskText.js'
import { useChecklist } from '../useChecklist.js'
import ChecklistIcon from './ChecklistIcon.vue'

const props = defineProps({
  row: { type: Object, required: true },
  selected: { type: Boolean, default: false },
  showList: { type: Boolean, default: true },
  readonly: { type: Boolean, default: false }
})
defineEmits(['select'])

const router = useRouter()
const store = useChecklist()
const task = computed(() => props.row.task)
const pending = computed(() => store.pending(task.value))
const list = computed(() => store.findList(task.value.listId))
const closed = computed(() => task.value.status !== 'open')
const late = computed(() => !closed.value && task.value.dueDate < store.today)
const startable = computed(() => !props.readonly && !closed.value && !props.row.depth && PRACTICE_LISTS.includes(task.value.listId))
const progress = computed(() => {
  const children = subtasksOf(store.tasks, task.value.id)
  return children.length ? `${children.filter((child) => child.status !== 'open').length}/${children.length}` : ''
})

async function start() {
  const route = await store.practiceRoute(task.value)
  if (route) router.push(route).catch(() => {})
}
</script>
