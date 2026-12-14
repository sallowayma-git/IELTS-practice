<template>
  <nav class="cl-rail" :aria-label="t('checklist.views')">
    <router-link v-for="item in smart" :key="item.id" class="cl-nav" :class="{ 'is-active': view === item.id }"
      :to="target(item.id)" :aria-current="view === item.id ? 'page' : undefined" :data-view="item.id">
      <ChecklistIcon :name="item.icon" /><span class="cl-nav__name">{{ item.label }}</span><span class="cl-count t-num">{{ count(item.id) }}</span>
    </router-link>
    <header class="cl-rail__head">
      <span>{{ t('checklist.lists') }}</span>
      <button type="button" class="cl-more" :aria-label="t('checklist.add-list')" :title="t('checklist.add-list')" data-add-list @click="editing = {}"><ChecklistIcon name="plus" /></button>
    </header>
    <div v-for="list in lists" :key="list.id" class="cl-nav-wrap" :class="{ 'is-own': !list.builtin }">
      <router-link class="cl-nav" :class="{ 'is-active': view === list.id }" :to="target(list.id)" :data-tone="list.color" :data-view="list.id"
        :aria-current="view === list.id ? 'page' : undefined" @contextmenu.prevent="list.builtin || (editing = list)">
        <i class="cl-dot" aria-hidden="true"></i><span class="cl-nav__name">{{ store.listName(list.id) }}</span><span class="cl-count t-num">{{ count(list.id) }}</span>
      </router-link>
      <button v-if="!list.builtin" type="button" class="cl-more" :aria-label="`${t('checklist.edit-list')} ${list.name}`" data-edit-list @click="editing = list"><ChecklistIcon name="more" /></button>
    </div>
    <ListDialog v-if="editing" :list="editing" @close="editing = null" @created="$router.push(target($event))" />
  </nav>
</template>

<script setup>
import { computed, ref } from 'vue'
import { t } from '@/i18n/index.js'
import { countOpen } from '../checklistCore.js'
import { useChecklist } from '../useChecklist.js'
import ChecklistIcon from './ChecklistIcon.vue'
import ListDialog from './ListDialog.vue'

defineProps({ view: { type: String, required: true } })
const store = useChecklist()
const editing = ref(null)
const smart = computed(() => [
  { id: 'today', icon: 'calendar', label: t('checklist.view-today') },
  { id: 'week', icon: 'week', label: t('checklist.view-week') },
  { id: 'inbox', icon: 'inbox', label: t('checklist.list-inbox') }
])
const lists = computed(() => store.lists.filter((list) => list.id !== 'inbox'))
const target = (view) => ({ name: 'Checklist', query: { view } })
const count = (view) => countOpen(store.tasks, view, store.today) || ''
</script>
