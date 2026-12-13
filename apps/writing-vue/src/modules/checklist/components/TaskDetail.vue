<template>
  <aside class="cl-detail" :aria-label="t('checklist.detail')" :data-tone="list?.color" data-task-detail @keydown.esc="$emit('close')">
    <header class="cl-detail__bar">
      <button class="cl-check" type="button" role="checkbox" :aria-checked="closed" :data-priority="task.priority"
        :aria-label="t(closed ? 'checklist.reopen' : 'checklist.complete', { title: task.title })" @click="store.toggle(task)">
        <ChecklistIcon v-if="closed" :name="task.status === 'abandoned' ? 'close' : 'check'" />
      </button>
      <div ref="dateBox" class="cl-pop" @keydown.esc.stop="dating = false">
        <button class="cl-detail__date" type="button" :class="{ 'is-late': late }" :disabled="closed" :aria-expanded="dating" data-detail-date @click="dating = !dating">
          <ChecklistIcon name="calendar" />{{ dateLabel }}
          <ChecklistIcon v-if="task.repeat" name="repeat" />
        </button>
        <div v-if="dating" class="cl-pop__panel">
          <MonthPicker :model-value="task.dueDate" :today="store.today" @update:model-value="setDate" />
          <label v-if="!task.parentId" class="cl-field"><span>{{ t('checklist.repeat') }}</span>
            <select :value="task.repeat || ''" @change="save({ repeat: $event.target.value || null })">
              <option value="">{{ t('checklist.repeat-none') }}</option>
              <option v-for="rule in REPEATS" :key="rule" :value="rule">{{ t(`checklist.repeat-${rule}`) }}</option>
            </select>
          </label>
          <button v-if="task.dueDate" type="button" class="btn btn-ghost btn-sm" @click="setDate(null)">{{ t('checklist.clear-date') }}</button>
        </div>
      </div>
      <button class="cl-more" type="button" aria-haspopup="menu" :aria-label="t('checklist.more', { title: task.title })" @click="store.openMenu($event, task)"><ChecklistIcon name="more" /></button>
      <button class="cl-more" type="button" :aria-label="t('checklist.close')" data-detail-close @click="$emit('close')"><ChecklistIcon name="close" /></button>
    </header>

    <div class="cl-detail__body">
      <button v-if="parent" type="button" class="cl-link" @click="$emit('select', parent.id)">{{ t('checklist.part-of', { title: parent.title }) }}</button>
      <textarea v-model="title" class="cl-detail__title" rows="1" maxlength="200" :aria-label="t('checklist.task-title')" data-detail-title
        @keydown.enter.prevent="$event.target.blur()" @blur="saveTitle"></textarea>
      <p v-if="origin || task.why" class="cl-detail__why"><b v-if="origin">{{ origin }}</b>{{ task.why }}</p>
      <p v-if="closed" class="cl-detail__why receipt">{{ receiptText(task) }}</p>
      <textarea v-model="note" class="cl-detail__note" rows="3" maxlength="10000" :aria-label="t('checklist.note')" :placeholder="t('checklist.note')" data-detail-note @blur="saveNote"></textarea>

      <section v-if="!task.parentId && (!closed || children.length)" class="cl-detail__subtasks" :aria-label="t('checklist.subtasks')">
        <TaskRow v-for="child in children" :key="child.id" :row="{ task: child, depth: 1, parent: task }" :show-list="false" @select="$emit('select', $event)" />
        <form v-if="!closed" class="cl-add cl-add--sub" @submit.prevent="addSubtask">
          <ChecklistIcon name="plus" />
          <input ref="subtaskField" v-model="subtask" class="cl-add__input" maxlength="200" :aria-label="t('checklist.add-subtask')" :placeholder="t('checklist.add-subtask')" data-add-subtask />
        </form>
      </section>
    </div>

    <footer class="cl-detail__foot">
      <div v-if="!closed" class="cl-detail__go">
        <button v-if="practising" type="button" class="btn btn-primary btn-sm" @click="practise">{{ t('checklist.practice') }}</button>
        <button type="button" class="btn btn-secondary btn-sm" data-detail-focus @click="openFocusClock({ mode: 'down', task })">{{ t('checklist.focus-down') }}</button>
      </div>
      <label v-if="!closed && AUTO_CHECK_LISTS.includes(task.listId)" class="cl-field">
        <span>{{ t('checklist.auto-check') }}</span>
        <input type="checkbox" :checked="task.autoCheck" data-auto-check @change="save({ autoCheck: $event.target.checked })" />
      </label>
      <label class="cl-field"><span>{{ t('checklist.list') }}</span>
        <select :value="task.listId" @change="save({ listId: $event.target.value })">
          <option v-for="item in store.lists" :key="item.id" :value="item.id">{{ store.listName(item.id) }}</option>
        </select>
      </label>
      <label class="cl-field"><span>{{ t('checklist.estimate') }}</span>
        <span class="cl-field__unit"><input type="number" min="1" max="600" :value="task.minutes" @change="saveMinutes" />{{ t('checklist.estimate-unit') }}</span>
      </label>
      <p v-if="task.focusSeconds >= 60" class="cl-detail__focus"><ChecklistIcon name="focus" />{{ t('checklist.focused', { count: Math.floor(task.focusSeconds / 60) }) }}</p>
    </footer>
  </aside>
</template>

<script setup>
import { computed, nextTick, onBeforeUnmount, ref, watch } from 'vue'
import { useRouter } from 'vue-router'
import { t } from '@/i18n/index.js'
import { openFocusClock } from '@/modules/focus-clock/focusClock.js'
import { AUTO_CHECK_LISTS, PRACTICE_LISTS, REPEATS, subtasksOf } from '../checklistCore.js'
import { dayText, lateText, originText, receiptText } from '../taskText.js'
import { useChecklist } from '../useChecklist.js'
import { useOutsidePress } from '../useOutsidePress.js'
import ChecklistIcon from './ChecklistIcon.vue'
import MonthPicker from './MonthPicker.vue'
import TaskRow from './TaskRow.vue'

// Mounted with :key="task.id", so the drafts below always belong to this task.
const props = defineProps({ task: { type: Object, required: true }, focusSubtask: { type: Boolean, default: false } })
defineEmits(['close', 'select'])

const router = useRouter()
const store = useChecklist()
const title = ref(props.task.title)
const note = ref(props.task.note)
const subtask = ref('')
const subtaskField = ref(null)
const dating = ref(false)
const dateBox = ref(null)
useOutsidePress(dateBox, () => { dating.value = false })

const list = computed(() => store.findList(props.task.listId))
const closed = computed(() => props.task.status !== 'open')
const late = computed(() => !closed.value && props.task.dueDate && props.task.dueDate < store.today)
const dateLabel = computed(() => {
  const { dueDate } = props.task
  if (!dueDate) return t('checklist.no-date')
  return (late.value ? lateText : dayText)(dueDate, store.today)
})
const parent = computed(() => props.task.parentId && store.findTask(props.task.parentId))
const children = computed(() => subtasksOf(store.tasks, props.task.id))
const origin = computed(() => originText(props.task))
const practising = computed(() => PRACTICE_LISTS.includes(props.task.listId))

watch(() => props.task.title, (value) => { title.value = value })
watch(() => props.task.note, (value) => { note.value = value })
watch(() => props.focusSubtask, async (wanted) => {
  if (!wanted) return
  await nextTick()
  subtaskField.value?.focus()
}, { immediate: true, flush: 'post' })

const save = (patch) => store.update(props.task.id, patch)

async function saveTitle() {
  const value = title.value.trim()
  if (value && value !== props.task.title) await save({ title: value })
  title.value = props.task.title
}

function saveNote() {
  if (note.value !== props.task.note) void save({ note: note.value })
}

function saveMinutes(event) {
  const value = Math.round(Number(event.target.value))
  if (!event.target.value || (value >= 1 && value <= 600)) void save({ minutes: value || null })
  else event.target.value = props.task.minutes ?? ''
}

function setDate(dueDate) {
  dating.value = false
  void save({ dueDate })
}

async function addSubtask() {
  const text = subtask.value.trim()
  if (!text) return
  subtask.value = ''
  if (!await store.add({ title: text, parentId: props.task.id })) subtask.value ||= text
}

async function practise() {
  const route = await store.practiceRoute(props.task)
  if (route) router.push(route).catch(() => {})
}

// Removing a focused field does not fire blur, so save the description here too.
onBeforeUnmount(saveNote)
</script>
