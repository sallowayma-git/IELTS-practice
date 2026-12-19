<template>
  <div class="workspace cal-page" :class="{ 'has-detail': cal.task }" :data-calendar="cal.view" @pointerdown="onPointerdown" @dragstart.prevent>
    <header class="cal-bar">
      <button type="button" class="btn btn-secondary btn-sm" data-cal-today @click="cal.nav.show({ date: undefined })">{{ t('checklist.today') }}</button>
      <div class="cal-bar__turn">
        <button type="button" class="cal-icon" :aria-label="t('calendar.previous')" data-cal-previous @click="turn(-1)"><ChecklistIcon name="left" /></button>
        <button type="button" class="cal-icon" :aria-label="t('calendar.next')" data-cal-next @click="turn(1)"><ChecklistIcon name="right" /></button>
      </div>
      <h1 class="heading-serif">{{ title }}</h1>
      <button type="button" class="btn btn-secondary btn-sm" data-cal-add @click="addOn">{{ t('calendar.new-task') }}</button>
      <div class="segmented" role="group" :aria-label="t('calendar.views')">
        <button v-for="view in VIEWS" :key="view" type="button" class="segmented-item" :aria-pressed="cal.view === view" :data-cal-view="view" @click="cal.nav.show({ calendar: view })">{{ t(`calendar.${view}`) }}</button>
      </div>
      <button type="button" class="cal-icon" :aria-label="t('calendar.close')" :title="t('calendar.close')" data-cal-close @click="cal.nav.close"><ChecklistIcon name="close" /></button>
    </header>

    <aside class="cal-rail">
      <MonthPicker :key="cal.date.slice(0, 7)" :model-value="cal.date" :today="cal.store.today" @update:model-value="cal.nav.show({ date: $event })" />
      <fieldset class="cal-layers">
        <legend class="sr-only">{{ t('calendar.layers') }}</legend>
        <label><input v-model="cal.layers.tasks" type="checkbox" data-cal-layer="tasks" />{{ t('calendar.plan') }}</label>
        <label><input v-model="cal.layers.practice" type="checkbox" data-cal-layer="practice" />{{ t('calendar.practice') }}</label>
      </fieldset>
      <section class="cal-waiting" :aria-label="t('calendar.unscheduled')">
        <h2>{{ t('calendar.unscheduled') }} <span class="cl-count t-num">{{ cal.unscheduled.length }}</span></h2>
        <CalendarItem v-for="item in waiting" :key="item.key" :item="item" :class="{ 'is-away': item.key === drag?.key }" @open="openItem" />
        <p v-if="!cal.unscheduled.length">{{ t('calendar.all-scheduled') }}</p>
      </section>
    </aside>

    <main class="cal-main">
      <p v-if="problem" class="inline-message inline-message-error" role="alert">{{ problem }} <button type="button" class="btn btn-ghost btn-sm" @click="retry">{{ t('checklist.retry') }}</button></p>
      <MonthView v-if="cal.view === 'month'" :days="cal.days" :items="items" :date="cal.date" :today="cal.store.today" :held-key="drag?.key" :selected-id="cal.task?.id" @go="goToDay" @open="openItem" />
      <TimeView v-else :days="cal.days" :items="items" :today="cal.store.today" :layers="cal.layers" :held-key="drag?.key" :selected-id="cal.task?.id" @go="goToDay" @open="openItem" />
    </main>

    <AtlasHistoryDialog v-if="importedRecord" :record="importedRecord" @close="importedRecord = null" />
    <TaskDetail v-if="cal.task" :key="cal.task.id" :task="cal.task" @close="cal.nav.show({})" @select="cal.nav.show({ task: $event })" />
    <Teleport v-if="slot" to="body"><div class="atlas-paper cl-menu-layer"><NewTask :key="`${slot.day}${slot.start}`" :at="slot" @close="slot = null" /></div></Teleport>
  </div>
</template>

<script setup>
import { computed, shallowRef } from 'vue'
import { useRouter } from 'vue-router'
import { t, formatUiDate } from '@/i18n/index.js'
import ChecklistIcon from '@/modules/checklist/components/ChecklistIcon.vue'
import MonthPicker from '@/modules/checklist/components/MonthPicker.vue'
import TaskDetail from '@/modules/checklist/components/TaskDetail.vue'
import AtlasHistoryDialog from '@/modules/history/components/AtlasHistoryDialog.vue'
import CalendarItem from './components/CalendarItem.vue'
import MonthView from './components/MonthView.vue'
import NewTask from './components/NewTask.vue'
import TimeView from './components/TimeView.vue'
import { VIEWS, turnPage } from './calendarCore.js'
import { useCalendar } from './useCalendar.js'
import { useCalendarDrag } from './useCalendarDrag.js'
import './calendar.css'

const router = useRouter()
const cal = useCalendar()
const importedRecord = shallowRef(null)
/** The time a new task is being typed for. */
const slot = shallowRef(null)

const waiting = computed(() => cal.unscheduled.map((task) => ({ key: task.id, kind: 'task', day: null, start: null, end: null, ghost: false, task })))
const movable = (item) => item?.kind === 'task' && !item.ghost && item.task.status === 'open' && !cal.store.pending(item.task)
const { drag, onPointerdown } = useCalendarDrag({
  find: (key) => [...cal.items, ...waiting.value].find((item) => item.key === key && movable(item)) || null,
  save: (item, patch) => cal.store.update(item.task.id, patch),
  draw: (next) => { slot.value = next }
})

/** The stored items, with the dragged or drafted one where it would land. */
const items = computed(() => {
  const held = drag.value?.item
  const draft = slot.value && { ...slot.value, key: 'draft', kind: 'draft' }
  return [...cal.items.filter((item) => item.key !== held?.key), held?.day && held, draft].filter(Boolean)
})
const problem = computed(() => cal.error || cal.store.error)
const retry = () => cal.error ? cal.load() : cal.store.load()

const title = computed(() => {
  const name = (day, options) => formatUiDate(`${day}T12:00:00`, options)
  if (cal.view === 'month') return name(cal.date, { year: 'numeric', month: 'long' })
  if (cal.view === 'day') return name(cal.date, { year: 'numeric', month: 'long', day: 'numeric', weekday: 'long' })
  return `${name(cal.range.from, { year: 'numeric', month: 'long', day: 'numeric' })} – ${name(cal.range.to, { month: 'long', day: 'numeric' })}`
})

const turn = (count) => cal.nav.show({ date: turnPage(cal.view, cal.date, count) })
const goToDay = (date) => cal.nav.show({ calendar: 'day', date })

function addOn(event) {
  const box = event.currentTarget.getBoundingClientRect()
  slot.value = { day: cal.date, start: null, end: null, x: box.left, y: box.bottom + 28 }
}

function openItem({ kind, task, session }) {
  if (kind === 'task') cal.nav.show({ task: task.id })
  else if (session?.savedRecord) importedRecord.value = session.savedRecord
  else if (session?.route) router.push(session.route).catch(() => {})
}
</script>
