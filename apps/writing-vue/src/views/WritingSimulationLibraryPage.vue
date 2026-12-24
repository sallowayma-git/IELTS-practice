<script setup>
import { t, formatUiDate, formatUiError } from '../i18n/index.js'
import { onBeforeUnmount, onMounted, ref } from 'vue'
import { listWritingSimulations } from '@/api/writing-simulation-repository.js'
import {
  WRITING_SIMULATION_TASKS as tasks,
  WRITING_SIMULATION_TASK_LABELS as labels,
  WRITING_SIMULATION_STATUS as statusLabels,
  writingSimulationRoute
} from '@/modules/writing/writingSimulationRoutes.js'

let active = true

const pageSize = 20
const offset = ref(0)
const total = ref(0)
const items = ref([])
const listLoading = ref(true)
const listError = ref('')

async function loadList(nextOffset = offset.value) {
  if (!active) return
  listLoading.value = true
  listError.value = ''
  try {
    const result = await listWritingSimulations(pageSize, nextOffset)
    if (!active) return
    items.value = result.items
    total.value = result.total
    offset.value = nextOffset
  } catch (failure) {
    if (active) listError.value = formatUiError(failure, 'writing.could-not-load-simulation-history')
  } finally {
    if (active) listLoading.value = false
  }
}

onMounted(() => { void loadList(0) })
onBeforeUnmount(() => { active = false })
</script>

<template>
  <div class="simulation-library">
    <header class="page-header has-rule">
      <div class="page-header-top">
        <div>
          <h1>{{ t('writing.full-writing-simulation') }}</h1>
          <p class="page-header-desc">{{ t('writing.task-1-and-task-2-share-60') }}</p>
        </div>
        <div class="page-header-actions">
          <router-link :to="{ name: 'Compose' }" class="btn btn-secondary">{{ t('writing.back-to-single-task-writing') }}</router-link>
          <router-link :to="{ name: 'TopicManage', query: { suite: '1' } }" class="btn btn-primary"
            data-tour="writing-simulation-setup">{{ t('reading.build-a-set-2') }}</router-link>
        </div>
      </div>
    </header>

    <section class="card simulation-records" aria-labelledby="simulation-records-title">
      <h2 id="simulation-records-title">{{ t('writing.simulation-history') }}</h2>
      <p v-if="listLoading" class="section-meta" role="status">{{ t('writing.loading-simulations') }}</p>
      <div v-else-if="listError" class="inline-message inline-message-error">
        <p role="alert">{{ listError }}</p>
        <button type="button" class="btn btn-secondary btn-sm" @click="loadList()">{{ t('writing.retry-loading') }}</button>
      </div>
      <p v-else-if="!items.length" class="section-meta">{{ t('writing.no-writing-simulations-yet') }}</p>
      <ul v-if="items.length" class="simulation-list">
        <li v-for="item in items" :key="item.id">
          <div>
            <time :datetime="item.startedAt">{{ formatUiDate(item.startedAt, { dateStyle: 'medium', timeStyle: 'short' }) }}</time>
            <ul>
              <li v-for="task in tasks" :key="task">
                {{ labels[task] }} · {{ item[task] ? statusLabels[item[task].status] : t('writing.record-deleted') }}
                <p v-if="item[task]" lang="en">{{ item[task].title }}</p>
              </li>
            </ul>
          </div>
          <router-link :to="writingSimulationRoute(item.id)" class="btn btn-secondary btn-sm">
            {{ item.submittedAt ? t('writing.view-submission') : t('writing.resume-simulation') }}
          </router-link>
        </li>
      </ul>
      <nav v-if="total > pageSize" class="simulation-pages" :aria-label="t('writing.simulation-history-pagination')">
        <button type="button" class="btn btn-secondary btn-sm" :disabled="offset === 0 || listLoading"
          @click="loadList(Math.max(0, offset - pageSize))">{{ t('writing.previous') }}</button>
        <button type="button" class="btn btn-secondary btn-sm" :disabled="offset + pageSize >= total || listLoading"
          @click="loadList(offset + pageSize)">{{ t('writing.next') }}</button>
      </nav>
    </section>
  </div>
</template>

<style scoped>
.simulation-library { display: grid; gap: var(--anth-space-5); width: 100%; max-width: 76rem; margin-inline: auto; }
.simulation-records { padding: var(--anth-space-5); display: grid; gap: var(--anth-space-3); }
.simulation-list p { overflow-wrap: anywhere; }
.simulation-list, .simulation-list ul { list-style: none; margin: 0; padding: 0; }
.simulation-list > li { display: flex; flex-wrap: wrap; justify-content: space-between; align-items: start; gap: var(--anth-space-2); border-block-start: 1px solid var(--anth-rule); padding: var(--anth-space-3) 0; }
.simulation-list ul { display: grid; gap: var(--anth-space-2); margin-block-start: var(--anth-space-2); }
.simulation-pages { display: flex; gap: var(--anth-space-2); }
</style>
