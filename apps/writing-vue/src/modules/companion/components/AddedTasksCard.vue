<template>
  <aside class="co-tasks" data-schedule-card>
    <header class="co-tasks__head">
      <b>{{ heading }}</b>
      <button v-if="canUndo" class="co-act" type="button" :disabled="busy" data-undo-schedule @click="undo">{{ t('companion.edits-undo') }}</button>
      <router-link v-if="edits.length" class="co-act" :to="calendarLink" data-open-calendar>{{ t('companion.edits-calendar') }}</router-link>
      <router-link v-else class="co-act" :to="{ name: 'Checklist' }">{{ t('companion.tasks-open') }}</router-link>
    </header>
    <ul v-if="edits.length" class="co-tasks__list">
      <li v-for="(edit, index) in edits" :key="index" :class="{ 'is-undone': edit.undo === 'undone' }" data-schedule-line>
        <span>{{ line(edit) }}</span>
        <em v-if="edit.undo === 'skipped'">{{ t('companion.edits-skipped') }}</em>
      </li>
    </ul>
    <TaskRow v-for="task in legacyTasks" :key="task.id" :row="{ task, depth: 0, parent: null }" @select="show" />
    <p v-if="error" class="co-tasks__gone" role="alert">{{ error }}</p>
  </aside>
</template>

<script setup>
// One card for everything an answer changed on the schedule. Messages from
// before schedule edits only know the ids of the tasks they added; the
// checklist says what those look like now.
import { computed, ref, watch } from 'vue'
import { useRouter } from 'vue-router'
import { t, formatUiError } from '@/i18n/index.js'
import { undoSchedule } from '@/api/companion-client.js'
import { localDayOf } from '@/modules/checklist/checklistCore.js'
import TaskRow from '@/modules/checklist/components/TaskRow.vue'
import { dayText } from '@/modules/checklist/taskText.js'
import { useChecklist } from '@/modules/checklist/useChecklist.js'
import { clock } from '@/modules/calendar/calendarCore.js'
import { changedFields, endMinute, firstDay, undoOutcome } from '../scheduleEdits.js'

const props = defineProps({
  edits: { type: Array, default: () => [] },
  ids: { type: Array, default: () => [] },
  messageId: { type: String, default: '' }
})
const emit = defineEmits(['update'])
const router = useRouter()
const store = useChecklist()
const busy = ref(false)
const error = ref('')
const today = computed(() => localDayOf(Date.now()))
const outcome = computed(() => undoOutcome(props.edits))
const canUndo = computed(() => props.messageId && props.edits.length && !outcome.value.decided)
const legacyTasks = computed(() => props.ids.map(store.findTask).filter(Boolean))
const calendarLink = computed(() => ({ name: 'Checklist', query: { calendar: 'day', date: firstDay(props.edits, today.value) } }))

const heading = computed(() => {
  const { decided, undone, skipped } = outcome.value
  if (!decided) return t('companion.edits-title')
  return skipped ? t('companion.edits-undone-some', { undone, skipped }) : t('companion.edits-undone', { count: undone })
})

watch(() => props.ids.length, (count) => { if (count) void store.load() }, { immediate: true })

const noTime = () => t('companion.edits-no-time')
const timeOf = (minute) => (minute == null ? noTime() : clock(minute))
const lengthOf = (minutes) => (minutes == null ? '—' : t('companion.edits-minutes', { count: minutes }))

function placeText({ dueDate, startMinute, minutes }) {
  if (startMinute == null) return dueDate ? dayText(dueDate, today.value) : ''
  const day = dueDate ? `${dayText(dueDate, today.value)} ` : ''
  return `${day}${clock(startMinute)}–${clock(endMinute(startMinute, minutes))}`
}

function partText({ field, from, to }) {
  if (field === 'title') return `${from} → ${to}`
  if (field === 'dueDate') return `${from ? dayText(from, today.value) : '—'} → ${to ? dayText(to, today.value) : '—'}`
  return field === 'startMinute' ? `${timeOf(from)} → ${timeOf(to)}` : `${lengthOf(from)} → ${lengthOf(to)}`
}

function line(edit) {
  if (edit.kind === 'abandoned') return t('companion.edits-abandon', { title: edit.title })
  if (edit.kind === 'added') return t('companion.edits-add', { title: edit.title, place: placeText(edit.after) }).replace(/ · $/, '')
  const fields = changedFields(edit)
  const moved = (name) => fields.some(({ field }) => field === name)
  // A change of time alone still says which day it is on.
  const day = !moved('dueDate') && edit.after.dueDate ? dayText(edit.after.dueDate, today.value) : ''
  return [moved('title') ? '' : edit.title, day, ...fields.map(partText)].filter(Boolean).join(' · ')
}

async function undo() {
  busy.value = true
  error.value = ''
  try {
    emit('update', { scheduleEdits: await undoSchedule(props.messageId) })
    void store.load()
  } catch (failure) {
    error.value = formatUiError(failure, 'companion.edits-undo-failed')
  } finally {
    busy.value = false
  }
}

function show(id) {
  router.push({ name: 'Checklist', query: { view: store.findTask(id).listId, task: id } }).catch(() => {})
}
</script>
