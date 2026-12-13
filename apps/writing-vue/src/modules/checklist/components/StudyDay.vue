<template>
  <section class="cl-day" data-study-day>
    <label class="cl-field"><span>{{ t('checklist.day-label') }}</span>
      <input v-model="day" class="input" type="date" :max="store.today" required />
    </label>
    <p v-if="failed" class="inline-message inline-message-error" role="alert">{{ t('checklist.day-failed') }} <button type="button" class="btn btn-ghost btn-sm" @click="load">{{ t('checklist.retry') }}</button></p>
    <TaskRow v-for="task in tasks" :key="task.id" :row="{ task, depth: 0, parent: null }" readonly />
    <p v-if="!failed && !tasks.length" class="cl-loading">{{ t(loading ? 'checklist.loading' : 'checklist.day-empty') }}</p>
  </section>
</template>

<script setup>
import { onMounted, ref, watch } from 'vue'
import { checklistAction } from '@/api/checklist-repository.js'
import { t } from '@/i18n/index.js'
import { useChecklist } from '../useChecklist.js'
import TaskRow from './TaskRow.vue'

// Read-only record of one day: what was finished, and what was planned but not.
const store = useChecklist()
const day = ref(store.today)
const tasks = ref([])
const loading = ref(true)
const failed = ref(false)

async function load() {
  const wanted = day.value
  if (!wanted) return
  loading.value = true
  failed.value = false
  const result = await checklistAction({ kind: 'day', day: wanted }).catch(() => null)
  if (wanted !== day.value) return
  tasks.value = result?.tasks || []
  failed.value = !result
  loading.value = false
}

watch(day, () => { tasks.value = []; void load() })
onMounted(async () => {
  // Rows take list names and colours from the shared checklist.
  if (!store.loaded) await store.load()
  await load()
})
</script>
