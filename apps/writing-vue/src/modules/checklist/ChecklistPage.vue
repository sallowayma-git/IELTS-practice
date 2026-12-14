<template>
  <CalendarView v-if="nav.view" />
  <div v-else class="workspace cl-page" :class="{ 'has-detail': task }" data-checklist-page>
    <ListRail :view="view" />
    <section class="cl-main" :aria-label="title">
      <header class="cl-main__head"><h1 class="heading-serif">{{ title }}</h1></header>
      <QuickAdd :view="view" />
      <p v-if="store.error" class="inline-message inline-message-error cl-error" role="alert">
        {{ store.error }} <button type="button" class="btn btn-ghost btn-sm" @click="store.load">{{ t('checklist.retry') }}</button>
      </p>
      <div class="cl-scroll scroll-region">
        <TaskGroups :groups="groups" :view="view" :selected-id="task?.id" :show-list="smart" @select="select" />
        <MascotState v-if="store.loaded && !groups.length" kind="empty" class="cl-empty" :desc="emptyText" />
        <p v-else-if="!store.loaded && !store.error" class="cl-loading">{{ t('checklist.loading') }}</p>
      </div>
    </section>
    <TaskDetail v-if="task" :key="task.id" :task="task" :focus-subtask="$route.query.subtask === '1'" @close="select('')" @select="select" />
    <aside v-else class="cl-detail cl-detail--empty"><p>{{ t('checklist.select-hint') }}</p></aside>
    <CalendarEntry view="week" />
  </div>
</template>

<script setup>
import { computed, defineAsyncComponent } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import { t } from '@/i18n/index.js'
import MascotState from '@/components/mascot/MascotState.vue'
import CalendarEntry from '@/modules/calendar/components/CalendarEntry.vue'
import { useCalendarRoute } from '@/modules/calendar/useCalendar.js'
import { buildGroups } from './checklistCore.js'
import { useChecklist } from './useChecklist.js'
import ListRail from './components/ListRail.vue'
import QuickAdd from './components/QuickAdd.vue'
import TaskDetail from './components/TaskDetail.vue'
import TaskGroups from './components/TaskGroups.vue'

const CalendarView = defineAsyncComponent(() => import('@/modules/calendar/CalendarView.vue'))
const SMART = ['today', 'week']
const route = useRoute()
const router = useRouter()
const store = useChecklist({ live: true })
const nav = useCalendarRoute()

// An unknown or deleted list falls back to today.
const view = computed(() => {
  const wanted = String(route.query.view || 'today')
  return SMART.includes(wanted) || store.findList(wanted) ? wanted : 'today'
})
const smart = computed(() => SMART.includes(view.value))
const title = computed(() => smart.value ? t(`checklist.view-${view.value}`) : store.listName(view.value))
const groups = computed(() => buildGroups(store.tasks, view.value, store.today))
const task = computed(() => store.findTask(String(route.query.task || '')))
const emptyText = computed(() => t(smart.value ? `checklist.empty-${view.value}` : 'checklist.empty-list'))

function select(id) {
  router.replace({ query: { view: view.value, ...(id ? { task: id } : {}) } }).catch(() => {})
}
</script>
