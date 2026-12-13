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
        <ChecklistIcon name="calendar" /><span>{{ dueDate ? dayText(dueDate, store.today) : t('checklist.no-date') }}</span>
      </button>
      <div v-if="pickDate" class="cl-pop__panel">
        <MonthPicker :model-value="dueDate" :today="store.today" @update:model-value="setDate" />
        <button v-if="dueDate" type="button" class="btn btn-ghost btn-sm" @click="setDate(null)">{{ t('checklist.clear-date') }}</button>
      </div>
    </div>
  </form>
</template>

<script setup>
import { ref, watch } from 'vue'
import { t } from '@/i18n/index.js'
import { draftFor } from '../checklistCore.js'
import { dayText } from '../taskText.js'
import { useChecklist } from '../useChecklist.js'
import { useOutsidePress } from '../useOutsidePress.js'
import ChecklistIcon from './ChecklistIcon.vue'
import MonthPicker from './MonthPicker.vue'

const props = defineProps({ view: { type: String, required: true } })
const store = useChecklist()
const title = ref('')
const listId = ref('inbox')
const dueDate = ref(null)
const pickDate = ref(false)
const dateBox = ref(null)
useOutsidePress(dateBox, () => { pickDate.value = false })

watch(() => [props.view, store.today], () => {
  const draft = draftFor(props.view, store.today)
  listId.value = draft.listId
  dueDate.value = draft.dueDate
}, { immediate: true })

function setDate(value) {
  dueDate.value = value
  pickDate.value = false
}

async function submit() {
  const text = title.value.trim()
  if (!text) return
  title.value = ''
  // A failed save gives the text back.
  if (!await store.add({ title: text, listId: listId.value, dueDate: dueDate.value })) title.value ||= text
}
</script>
