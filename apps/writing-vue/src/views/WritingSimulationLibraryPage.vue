<script setup>
import { t, formatUiDate, formatUiError } from '../i18n/index.js'
import { computed, onBeforeUnmount, onMounted, reactive, ref, watch } from 'vue'
import { useRouter } from 'vue-router'
import { listWritingTopics } from '@/api/topics-repository.js'
import { listWritingSimulations, startWritingSimulation } from '@/api/writing-simulation-repository.js'
import TopicPickerDialog from '@/modules/writing/components/TopicPickerDialog.vue'
import {
  WRITING_SIMULATION_TASKS as tasks,
  WRITING_SIMULATION_TASK_LABELS as labels,
  WRITING_SIMULATION_STATUS as statusLabels,
  writingSimulationRoute
} from '@/modules/writing/writingSimulationRoutes.js'
import { createRequestGate } from '@/utils/request-gate.js'
import { extractTextFromTiptap } from '@/utils/tiptap-text.js'
import { getWritingCategoryOptions } from '@/utils/writing-categories.js'

const router = useRouter()
const chosen = reactive({ task1: null, task2: null })
const picker = ref(null)
const category = ref('')
const topics = ref([])
const topicError = ref('')
const topicLoading = ref(false)
const topicScope = createRequestGate()
const starting = ref(false)
const startError = ref('')
let active = true
let startRequest

const pageSize = 20
const offset = ref(0)
const total = ref(0)
const items = ref([])
const listLoading = ref(true)
const listError = ref('')
const selected = computed(() => chosen.task1 && chosen.task2)

function openPicker(taskType) {
  category.value = chosen[taskType]?.category || ''
  picker.value = taskType
}

function selectTopic(topic) {
  if (topic.type !== picker.value) return
  chosen[picker.value] = topic
  picker.value = null
}

watch([picker, category], async ([taskType, matchCategory]) => {
  const request = topicScope.begin()
  topics.value = []
  topicError.value = ''
  topicLoading.value = Boolean(taskType)
  if (!taskType) return
  try {
    const result = await listWritingTopics({ taskType, category: matchCategory }, { limit: 500 })
    if (topicScope.isCurrent(request)) topics.value = result.data
  } catch (failure) {
    if (topicScope.isCurrent(request)) topicError.value = formatUiError(failure, 'writing.could-not-load-the-questions')
  } finally {
    if (topicScope.isCurrent(request)) topicLoading.value = false
  }
})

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

async function begin() {
  if (!selected.value || starting.value) return
  const task1TopicId = chosen.task1.id
  const task2TopicId = chosen.task2.id
  if (startRequest?.task1TopicId !== task1TopicId || startRequest.task2TopicId !== task2TopicId) {
    startRequest = { requestId: crypto.randomUUID(), task1TopicId, task2TopicId }
  }
  starting.value = true
  startError.value = ''
  try {
    const session = await startWritingSimulation(startRequest)
    if (active) await router.push(writingSimulationRoute(session.id))
  } catch (failure) {
    if (active) startError.value = formatUiError(failure, 'writing.could-not-start-the-simulation-try-again')
  } finally {
    if (active) starting.value = false
  }
}

onMounted(() => { void loadList(0) })
onBeforeUnmount(() => { active = false; topicScope.invalidate() })
</script>

<template>
  <div class="simulation-library">
    <header class="page-header has-rule">
      <div class="page-header-top">
        <div>
          <h1>{{ t('writing.full-writing-simulation') }}</h1>
          <p class="page-header-desc">{{ t('writing.task-1-and-task-2-share-60') }}</p>
        </div>
        <router-link :to="{ name: 'Compose' }" class="btn btn-secondary">{{ t('writing.back-to-single-task-writing') }}</router-link>
      </div>
    </header>

    <section class="card simulation-setup" aria-labelledby="simulation-setup-title" data-tour="writing-simulation-setup">
      <h2 id="simulation-setup-title">{{ t('writing.choose-a-question') }}</h2>
      <div class="simulation-topics">
        <div v-for="task in tasks" :key="task">
          <h3>{{ labels[task] }}</h3>
          <p v-if="chosen[task]" lang="en">{{ extractTextFromTiptap(chosen[task].title_json) }}</p>
          <button class="btn btn-secondary btn-sm" type="button" :disabled="starting" @click="openPicker(task)">
            {{ chosen[task] ? t('writing.change') : t('writing.choose') }} {{ labels[task] }} {{ t('writing.question') }}
          </button>
        </div>
      </div>
      <p v-if="startError" class="inline-message inline-message-error" role="alert">{{ startError }}</p>
      <button class="btn btn-primary" type="button" :disabled="!selected || starting" @click="begin">
        {{ starting ? t('writing.starting') : t('writing.start-simulation') }}
      </button>
    </section>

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

    <TopicPickerDialog v-if="picker" :topics="topics" :task-type="picker" :category="category"
      :category-options="getWritingCategoryOptions(picker)" :selected-topic-id="chosen[picker]?.id ?? null"
      :loading="topicLoading" :error="topicError" @select="selectTopic" @close="picker = null"
      @update:category="category = $event" />
  </div>
</template>

<style scoped>
.simulation-library { display: grid; gap: var(--anth-space-5); width: 100%; max-width: 76rem; margin-inline: auto; }
.simulation-setup, .simulation-records { padding: var(--anth-space-5); display: grid; gap: var(--anth-space-3); }
.simulation-setup > button { justify-self: start; }
.simulation-topics { display: grid; gap: var(--anth-space-3); grid-template-columns: repeat(auto-fit, minmax(min(18rem, 100%), 1fr)); }
.simulation-topics > div { border: 1px solid var(--anth-rule); padding: var(--anth-space-3); min-width: 0; }
.simulation-topics p, .simulation-list p { overflow-wrap: anywhere; }
.simulation-list, .simulation-list ul { list-style: none; margin: 0; padding: 0; }
.simulation-list > li { display: flex; flex-wrap: wrap; justify-content: space-between; align-items: start; gap: var(--anth-space-2); border-block-start: 1px solid var(--anth-rule); padding: var(--anth-space-3) 0; }
.simulation-list ul { display: grid; gap: var(--anth-space-2); margin-block-start: var(--anth-space-2); }
.simulation-pages { display: flex; gap: var(--anth-space-2); }
</style>
