<template>
  <form ref="root" class="cal-new" :style="place" role="dialog" :aria-label="t('calendar.new-task')" data-calendar-new @submit.prevent="submit" @keydown.esc.stop="$emit('close')">
    <input ref="field" v-model="title" class="input" maxlength="200" :placeholder="t('calendar.new-placeholder')" :aria-label="t('checklist.task-title')" />
    <p class="cal-new__when t-num">{{ when }}</p>
    <div class="cal-new__foot">
      <select v-model="listId" :aria-label="t('checklist.list')"><option v-for="list in store.lists" :key="list.id" :value="list.id">{{ store.listName(list.id) }}</option></select>
      <button type="submit" class="btn btn-primary btn-sm" :disabled="!title.trim()">{{ t('checklist.save') }}</button>
    </div>
  </form>
</template>

<script setup>
import { computed, nextTick, onMounted, ref } from 'vue'
import { t } from '@/i18n/index.js'
import { dayText } from '@/modules/checklist/taskText.js'
import { useChecklist } from '@/modules/checklist/useChecklist.js'
import { useOutsidePress } from '@/modules/checklist/useOutsidePress.js'
import { clock } from '../calendarCore.js'

/** `at`: `{ day, start, end, x, y }`, start null for a task without a time. */
const props = defineProps({ at: { type: Object, required: true } })
const emit = defineEmits(['close'])

const EDGE = 8
const store = useChecklist()
const root = ref(null)
const field = ref(null)
const title = ref('')
const listId = ref('inbox')
const place = ref({ left: `${props.at.x}px`, top: `${props.at.y}px` })
useOutsidePress(root, () => emit('close'))

const when = computed(() => {
  const { day, start, end } = props.at
  return [dayText(day, store.today), start === null ? t('calendar.no-time') : `${clock(start)}–${clock(end)}`].join(' · ')
})

async function submit() {
  const text = title.value.trim()
  if (!text) return
  const { day, start, end } = props.at
  const saved = await store.add({
    title: text, listId: listId.value, dueDate: day, startMinute: start, minutes: start === null ? null : end - start
  })
  if (saved) emit('close')
}

onMounted(async () => {
  await nextTick()
  const box = root.value.getBoundingClientRect()
  place.value = {
    left: `${Math.max(EDGE, Math.min(props.at.x + 12, innerWidth - box.width - EDGE))}px`,
    top: `${Math.max(EDGE, Math.min(props.at.y - 20, innerHeight - box.height - EDGE))}px`
  }
  field.value.focus()
})
</script>
