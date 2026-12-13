<template>
  <aside class="co-tasks" data-added-tasks>
    <header class="co-tasks__head">
      <b>{{ t('companion.tasks-added') }}</b>
      <button v-if="open.length" class="co-act" type="button" :disabled="busy" data-undo-tasks @click="undo">{{ t('companion.tasks-undo') }}</button>
      <router-link class="co-act" :to="{ name: 'Checklist', query: { view: 'week' } }">{{ t('companion.tasks-open') }}</router-link>
    </header>
    <TaskRow v-for="task in tasks" :key="task.id" :row="{ task, depth: 0, parent: null }" @select="show" />
    <p v-if="store.loaded && !tasks.length" class="co-tasks__gone">{{ t('companion.tasks-gone', { count: ids.length }) }}</p>
    <p v-if="store.error" class="co-tasks__gone" role="alert">{{ store.error }}</p>
  </aside>
</template>

<script setup>
// Tasks Nina put on the checklist. The message keeps only their ids; what they
// look like now comes from the checklist.
import { computed, ref, watch } from 'vue'
import { useRouter } from 'vue-router'
import { t } from '@/i18n/index.js'
import TaskRow from '@/modules/checklist/components/TaskRow.vue'
import { useChecklist } from '@/modules/checklist/useChecklist.js'

const props = defineProps({ ids: { type: Array, required: true } })
const router = useRouter()
const store = useChecklist()
const busy = ref(false)
const tasks = computed(() => props.ids.map(store.findTask).filter(Boolean))
const open = computed(() => tasks.value.filter((task) => task.status === 'open'))

watch(() => props.ids.length, () => { void store.load() }, { immediate: true })

async function undo() {
  busy.value = true
  for (const task of open.value) await store.act('remove', task.id)
  busy.value = false
}

function show(id) {
  router.push({ name: 'Checklist', query: { view: store.findTask(id).listId, task: id } }).catch(() => {})
}
</script>
