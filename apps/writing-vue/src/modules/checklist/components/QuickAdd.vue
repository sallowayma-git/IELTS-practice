<template>
  <form class="cl-add" :class="{ 'is-active': title }" @submit.prevent="submit">
    <ChecklistIcon name="plus" />
    <input v-model="title" class="cl-add__input" maxlength="200" data-checklist-add
      :aria-label="t('checklist.add')" :placeholder="t('checklist.add-placeholder')" />
    <select v-model="listId" class="cl-add__list" :aria-label="t('checklist.list')">
      <option v-for="list in store.lists" :key="list.id" :value="list.id">{{ store.listName(list.id) }}</option>
    </select>
    <div ref="dateBox" class="cl-pop" @keydown.esc.stop="pickDate = false">
      <button class="cl-add__date" type="button" :aria-expanded="pickDate" :aria-label="t('checklist.pick-date')" @click="pickDate = !pickDate">
        <ChecklistIcon name="calendar" /><span>{{ schedule.dueDate ? whenText(schedule, store.today) : t('checklist.no-date') }}</span>
        <ChecklistIcon v-if="schedule.repeat" name="repeat" role="img" :aria-label="repeatText(schedule.repeat)" />
      </button>
      <div v-if="pickDate" class="cl-pop__panel">
        <SchedulePicker :value="schedule" :today="store.today" @save="setSchedule" />
      </div>
    </div>
  </form>
</template>

<script setup>
import { ref, watch } from 'vue'
import { t } from '@/i18n/index.js'
import { draftFor, withDate } from '../checklistCore.js'
import { repeatText, whenText } from '../taskText.js'
import { useChecklist } from '../useChecklist.js'
import { useOutsidePress } from '@/composables/useOutsidePress.js'
import ChecklistIcon from './ChecklistIcon.vue'
import SchedulePicker from './SchedulePicker.vue'

const props = defineProps({ view: { type: String, required: true } })
const store = useChecklist()
const title = ref('')
const listId = ref('inbox')
const schedule = ref(withDate({}, null))
const pickDate = ref(false)
const dateBox = ref(null)
useOutsidePress(dateBox, () => { pickDate.value = false })

function reset() {
  const draft = draftFor(props.view, store.today)
  listId.value = draft.listId
  schedule.value = { ...withDate({}, null), dueDate: draft.dueDate }
}
watch(() => [props.view, store.today], reset, { immediate: true })

function setSchedule(value) {
  schedule.value = value
  pickDate.value = false
}

async function submit() {
  const text = title.value.trim()
  if (!text) return
  title.value = ''
  const planned = schedule.value
  // A repeat belongs to this one task, not to whatever is typed next.
  if (planned.repeat) schedule.value = { ...withDate({}, null), dueDate: draftFor(props.view, store.today).dueDate }
  // A failed save gives the text back.
  if (await store.add({ title: text, listId: listId.value, ...planned })) return
  title.value ||= text
  schedule.value = planned
}
</script>
