<template>
  <div class="compose-page">
    <header class="page-header has-rule">
      <div class="page-header-top">
        <div>
          <p class="page-header-kicker">{{ t('writing.writing') }}</p>
          <h1>{{ t('writing.writing-practice') }}</h1>
          <p class="page-header-desc compose-meta">
            <span>Task {{ taskType === 'task1' ? '1' : '2' }}</span>
            <span>{{ t('writing.recommended') }} <span class="t-num">{{ minWordCount }}–{{ targetWordCount }}</span> {{ t('writing.words') }}</span>
            <span>{{ topicMode === 'free' ? t('writing.free-writing') : t('writing.question-bank-2') }}</span>
          </p>
        </div>
        <router-link :to="{ name: 'TopicManage', query: { suite: '1' } }" class="btn btn-secondary">{{ t('reading.build-a-set-2') }}</router-link>
      </div>
    </header>

    <p v-if="draftLoadError" class="inline-message inline-message-error" role="alert">
      {{ draftLoadError }}
      <button type="button" class="btn btn-secondary btn-sm" @click="hydrateEntryState()">{{ t('writing.retry-loading') }}</button>
    </p>
    <section v-if="showDraftNotification" class="card draft-banner draft-notification">
      <div class="draft-banner__copy">
        <span class="page-header-kicker">{{ t('writing.recover-draft') }}</span>
        <strong>{{ t('writing.an-unsaved-draft-was-found') }}</strong>
        <p>{{ t('writing.resume-writing-or-discard-the-draft-and') }}</p>
      </div>
      <div class="draft-banner__actions">
        <button class="btn btn-ghost" :disabled="draftBusy" @click="handleDiscardDraft">
          {{ t('writing.discard') }}
        </button>
        <button class="btn btn-secondary" :disabled="draftBusy" @click="handleRecoverDraft">
          {{ t('writing.recover-draft-2') }}
        </button>
      </div>
    </section>

    <div class="practice-shell" :inert="showDraftNotification || (!draftReady && !!draftLoadError) || isSubmitting" :aria-busy="isSubmitting">
      <aside class="practice-left">
        <div class="config-toolbar" data-tour="writing-config">
          <div class="config-section">
            <span class="field-label">{{ t('writing.writing-task') }}</span>
            <div class="segmented">
              <button
                :class="['segmented-item', 'task-btn', { active: taskType === 'task1' }]"
                @click="selectTaskType('task1')"
              >
                Task 1
              </button>
              <button
                :class="['segmented-item', 'task-btn', { active: taskType === 'task2' }]"
                @click="selectTaskType('task2')"
              >
                Task 2
              </button>
            </div>
          </div>

          <div class="config-section">
            <span class="field-label">{{ t('writing.question-source') }}</span>
            <div class="segmented">
              <button
                :class="['segmented-item', 'mode-btn', { active: topicMode === 'free' }]"
                @click="selectTopicMode('free')"
              >
                {{ t('writing.free-writing') }}
              </button>
              <button
                :class="['segmented-item', 'mode-btn', { active: topicMode === 'bank' }]"
                @click="selectTopicMode('bank')"
              >
                {{ t('writing.choose-from-the-bank') }}
              </button>
            </div>
          </div>
        </div>

        <section class="card prompt-card" :class="{ 'is-folded': !promptOpen }" data-tour="writing-prompt">
          <button class="btn btn-ghost btn-sm prompt-fold" type="button" data-prompt-toggle :aria-expanded="promptOpen ? 'true' : 'false'"
            @click="promptOpen = !promptOpen">{{ promptOpen ? t('writing.hide-question') : t('writing.show-question') }}</button>
          <div v-if="topicMode === 'free'">
            <textarea
              id="custom-topic-text"
              v-model="customTopicText"
              :readonly="isSubmitting"
              class="textarea topic-input"
              :placeholder="customTopicPlaceholder"
              rows="4"
            ></textarea>
            <div v-if="taskType === 'task1'" class="field">
              <label for="custom-chart-facts">{{ t('writing.chart-data') }}</label>
              <textarea
                id="custom-chart-facts"
                v-model="customChartFacts"
                :readonly="isSubmitting"
                class="textarea topic-input"
                rows="4"
                maxlength="2000"
                :placeholder="t('writing.enter-the-figures-and-trends-from-the')"
              ></textarea>
            </div>
          </div>
          <div v-else class="prompt-content">
            <button
              id="topic-picker-trigger"
              type="button"
              class="topic-picker-field"
              aria-haspopup="dialog"
              :aria-expanded="showTopicPicker ? 'true' : 'false'"
              @click="showTopicPicker = true"
            >
              <span v-if="selectedTopic" class="topic-picker-field__body">
                <span class="topic-picker-field__tags">
                  <span :class="['tag', taskType === 'task1' ? 'tag-accent' : 'tag-info']">
                    {{ taskType === 'task1' ? 'Task 1' : 'Task 2' }}
                  </span>
                  <span class="tag tag-neutral">{{ currentTopicLabel }}</span>
                </span>
                <span class="topic-picker-field__title">{{ selectedTopicText }}</span>
              </span>
              <span v-else class="topic-picker-field__placeholder">{{ t('writing.choose-a-question-2') }}</span>
              <span class="topic-picker-field__action">{{ selectedTopic ? t('writing.change') : t('writing.choose-a-question') }}</span>
            </button>

            <div v-if="topicLoading" class="topic-status">{{ t('writing.loading') }}</div>
            <div v-else-if="topicError" class="topic-status topic-status--error">{{ topicError }}</div>
            <div v-else-if="selectedTopicText" class="prompt-selected">
              <p class="prompt-text t-body-lg">{{ selectedTopicText }}</p>
              <figure v-if="selectedTopicImage" class="prompt-image">
                <img :src="selectedTopicImage" :alt="t('writing.task-1-chart', { p0: (currentTopicLabel) })" />
              </figure>
            </div>
            <div v-else-if="topicsList.length === 0" class="topic-status">{{ t('writing.no-questions-in-this-category-2') }}</div>
          </div>
        </section>

      </aside>

      <section class="compose-editor">
        <div class="editor-head">
          <h2>{{ t('writing.essay') }}</h2>
          <p class="word-meta">{{ t('writing.target') }} <span class="t-num">{{ targetWordCount }}</span> {{ t('writing.words') }}</p>
        </div>

        <div v-if="error || restoreNotice" class="editor-notices">
          <div v-if="error" class="inline-message inline-message-error error-message">
            <span>{{ error }}</span>
          </div>
          <div v-if="restoreNotice" :class="['inline-message', 'restore-notice']">
            <span>{{ restoreNotice }}</span>
          </div>
        </div>

        <div class="editor-card" data-tour="writing-editor">
          <textarea
            v-model="content"
            :readonly="isSubmitting"
            class="textarea essay-input t-body-lg"
            :placeholder="placeholder"
            rows="18"
            spellcheck="false"
          ></textarea>

          <div class="editor-footer">
            <p class="word-status">
              <strong class="t-num" :class="{ 'is-warning': isWordCountLow }">{{ wordCount }}</strong>
              <span>{{ t('writing.words-2') }} </span>
              <span :class="{ 'is-warning': isWordCountLow }">
                {{ isWordCountLow ? t('writing.at-least-words', { p0: (minWordCount) }) : t('writing.word-count-target-met') }}
              </span>
            </p>

            <div class="editor-actions">
              <button class="btn btn-ghost" :disabled="!draftReady" @click="scheduleSave()">
                {{ t('writing.save-draft') }}
              </button>
              <button
                class="btn btn-primary btn-lg submit-btn" data-tour="writing-submit"
                :disabled="!canSubmit"
                @click="handleSubmit"
              >
                {{ isSubmitting ? t('writing.submitting') : t('writing.submit-for-assessment') }}
              </button>
            </div>
          </div>
        </div>
      </section>
    </div>

    <TopicPickerDialog
      v-if="showTopicPicker"
      :topics="topicsList"
      :task-type="taskType"
      :category="selectedCategory"
      :category-options="categoryOptions"
      :selected-topic-id="selectedTopicId"
      :loading="topicLoading"
      :error="topicError"
      @select="handlePickTopic"
      @close="showTopicPicker = false"
      @update:category="selectedCategory = $event"
    />

    <div v-if="showConfirmDialog" class="dialog-overlay">
      <div class="dialog">
        <h3>{{ isWordCountLow ? t('writing.below-the-word-count-target') : t('writing.chart-data-reminder') }}</h3>
        <p v-if="showChartFactsNotice" class="inline-message inline-message-warning">{{ t('writing.data-accuracy-cannot-be-checked-without-chart') }}</p>
        <p v-if="isWordCountLow">
          {{ t('writing.the-essay-is-short-aim-for-at') }} <strong>{{ minWordCount }}</strong> {{ t('writing.words-before-submitting') }}
          <br>{{ t('writing.current-word-count') }}<strong>{{ wordCount }}</strong> {{ t('writing.words') }}
        </p>
        <p>{{ t('writing.continue-anyway') }}</p>
        <div class="dialog-actions">
          <button class="btn btn-secondary" @click="showConfirmDialog = false">
            {{ t('writing.cancel') }}
          </button>
          <button class="btn btn-primary" @click="confirmSubmit">
            {{ t('writing.continue-submission') }}
          </button>
        </div>
      </div>
    </div>
  </div>
</template>

<script setup>
import { t, formatUiError } from '../i18n/index.js'
import { ref, computed, watch, onMounted, nextTick } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import { evaluate, resolveApiErrorMessage, topics as topicsApi } from '@/api/client.js'
import { useDraft } from '@/composables/useDraft.js'
import { useDraftLeaveGuard } from '@/modules/reading-unified/composables/useDraftLeaveGuard.js'
import { writingTopicModeToAttemptMode } from '@/api/writing-mode.js'
import { createRequestGate } from '@/utils/request-gate.js'
import TopicPickerDialog from '@/modules/writing/components/TopicPickerDialog.vue'
import { extractTextFromTiptap } from '@/utils/tiptap-text.js'
import {
  getWritingCategoryLabel,
  getWritingCategoryOptions,
  normalizeWritingCategory
} from '@/utils/writing-categories.js'

const router = useRouter()
const route = useRoute()

const taskType = ref(route.query.taskType === 'task1' ? 'task1' : 'task2')
const topicMode = ref('free')
// Stacked layouts can fold the question away to give the essay the window.
const promptOpen = ref(true)
const selectedCategory = ref('')
const selectedTopicId = ref(null)
const selectedTopic = ref(null)
const topicsList = ref([])
const topicLoading = ref(false)
const topicError = ref('')
const customTopicText = ref('')
const customChartFacts = ref('')
const content = ref('')
const isSubmitting = ref(false)
let evaluationTarget = null
const error = ref('')
const restoreNotice = ref('')
const showConfirmDialog = ref(false)
const showChartFactsNotice = ref(false)
const acknowledgedChartTopics = new Set()
const showTopicPicker = ref(false)
const showDraftNotification = ref(false)
const isRestoringDraft = ref(false)
const draftReady = ref(false)
const draftBusy = ref(false)
const draftLoadError = ref('')
const topicsRequestGate = createRequestGate()

function getResumeAttemptId() {
  const raw = Array.isArray(route.query.resumeAttemptId)
    ? route.query.resumeAttemptId[0]
    : route.query.resumeAttemptId
  const attemptId = String(raw || '').trim()
  return /^attempt-[a-z0-9_-]{1,128}$/i.test(attemptId) ? attemptId : null
}

const resumeAttemptId = getResumeAttemptId()

function invalidateTopicRequests() {
  topicsRequestGate.invalidate()
  topicLoading.value = false
  topicsList.value = []
}

const {
  activeTime,
  scheduleSave,
  flushScheduled,
  saveError,
  loadDraft,
  clearDraft,
  prepareSubmission,
  clearSubmittedDraft,
  hasDraft,
  releaseAutoSave,
  stopAutoSave
} = useDraft('compose-essay', () => ({
  task_type: taskType.value,
  topic_mode: topicMode.value,
  topic_id: topicMode.value === 'bank' ? selectedTopicId.value : null,
  topic_text: topicMode.value === 'free' ? customTopicText.value : selectedTopicText.value,
  chart_facts: taskType.value === 'task1' && topicMode.value === 'free' ? customChartFacts.value : '',
  category: selectedTopic.value?.category || selectedCategory.value,
  content: content.value,
  word_count: wordCount.value
}), { attemptId: resumeAttemptId })

function blockedDuringSubmission(to) {
  return isSubmitting.value && !(evaluationTarget && to?.name === 'Evaluating'
    && to.params.sessionId === evaluationTarget.params.sessionId)
}

useDraftLeaveGuard(async (to) => {
  if (blockedDuringSubmission(to)) return false
  const saved = await flushScheduled()
  if (!saved) error.value = saveError.value || t('writing.the-draft-was-not-saved-try-again')
  return saved && !blockedDuringSubmission(to)
}, (to, from) => isSubmitting.value || to.query.topicId !== from.query.topicId
  || to.query.taskType !== from.query.taskType || to.query.resumeAttemptId !== from.query.resumeAttemptId)

const categoryOptions = computed(() => getWritingCategoryOptions(taskType.value))

const selectedTopicText = computed(() => (
  selectedTopic.value ? extractTextFromTiptap(selectedTopic.value.title_json) : ''
))

const selectedTopicImage = computed(() => {
  const image = String(selectedTopic.value?.image_path || selectedTopic.value?.image_url || '').trim()
  return /^data:image\/(?:png|jpeg|jpg|webp);base64,/i.test(image) ? image : null
})

const currentTopicLabel = computed(() => {
  if (!selectedTopic.value) return ''
  return getWritingCategoryLabel(selectedTopic.value.category)
})


const wordCount = computed(() => {
  const text = content.value.trim()
  if (!text) return 0
  return text.split(/\s+/).filter((word) => word.length > 0).length
})

const minWordCount = computed(() => taskType.value === 'task1' ? 150 : 250)
const targetWordCount = computed(() => taskType.value === 'task1' ? 180 : 280)
const isWordCountLow = computed(() => wordCount.value < minWordCount.value)

const placeholder = computed(() => {
  if (topicMode.value === 'bank' && selectedTopicText.value) {
    return t('writing.current-question-write-your-answer-here', { p0: (selectedTopicText.value) })
  }

  return taskType.value === 'task1'
    ? t('writing.enter-your-task-1-response-describe-the')
    : t('writing.enter-your-task-2-response-explain-your')
})

const customTopicPlaceholder = computed(() => (
  taskType.value === 'task1'
    ? t('writing.enter-a-task-1-chart-question-or')
    : t('writing.enter-a-task-2-question-for-example')
))

function getSubmitBlockReason() {
  if (content.value.trim().length === 0) {
    return t('writing.enter-an-essay-first')
  }

  if (topicMode.value === 'free') {
    return customTopicText.value.trim().length > 0
      ? ''
      : t('writing.enter-a-question-for-free-writing')
  }

  if (topicLoading.value) {
    return t('writing.the-question-bank-is-still-loading-wait')
  }

  if (topicError.value) {
    return topicError.value || t('writing.could-not-load-the-question-bank-try')
  }

  if (selectedTopicId.value === null) {
    return t('writing.choose-a-question-from-the-bank-first')
  }

  if (!selectedTopic.value) {
    return t('writing.the-selected-question-is-no-longer-available')
  }

  return ''
}

const canSubmit = computed(() => (
  draftReady.value && !showDraftNotification.value &&
  !isSubmitting.value &&
  !getSubmitBlockReason()
))

function getRouteTopicId() {
  const rawTopicId = Array.isArray(route.query.topicId)
    ? route.query.topicId[0]
    : route.query.topicId
  const topicId = String(rawTopicId || '').trim()
  return topicId && topicId.length <= 160 ? topicId : null
}

function clearSelectedTopic() {
  selectedTopic.value = null
  selectedTopicId.value = null
}

function resetComposeWorkspace() {
  isRestoringDraft.value = true
  taskType.value = 'task2'
  topicMode.value = 'free'
  selectedCategory.value = ''
  clearSelectedTopic()
  topicsList.value = []
  topicLoading.value = false
  topicError.value = ''
  customTopicText.value = ''
  customChartFacts.value = ''
  acknowledgedChartTopics.clear()
  content.value = ''
  error.value = ''
  restoreNotice.value = ''
  showConfirmDialog.value = false
  showDraftNotification.value = false
  nextTick(() => {
    isRestoringDraft.value = false
  })
}

async function selectTaskType(nextTaskType) {
  const normalizedTaskType = nextTaskType === 'task1' ? 'task1' : 'task2'
  if (taskType.value === normalizedTaskType) return
  taskType.value = normalizedTaskType
  clearSelectedTopic()
  const normalizedCategory = normalizeWritingCategory(normalizedTaskType, selectedCategory.value)
  if (normalizedCategory !== selectedCategory.value) {
    selectedCategory.value = normalizedCategory
  }
  if (topicMode.value === 'bank') {
    await loadTopics(normalizedTaskType)
  }
}

async function selectTopicMode(nextMode) {
  const normalizedMode = nextMode === 'bank' ? 'bank' : 'free'
  if (topicMode.value === normalizedMode) return
  topicMode.value = normalizedMode
  clearSelectedTopic()
  restoreNotice.value = ''
  if (normalizedMode === 'bank') {
    await loadTopics(taskType.value)
  } else {
    invalidateTopicRequests()
    topicError.value = ''
  }
  scheduleSave()
}

async function hydrateEntryState(options = {}) {
  draftReady.value = false
  draftLoadError.value = ''
  try {
    // Holds autosave while a stored draft waits behind the banner: text typed
    // meanwhile is kept in the editor but never written over it.
    const hasExistingDraft = await hasDraft({ hold: true })
    if (getRouteTopicId()) {
      await hydrateFromPracticeAssetQuery({ preserveExistingDraft: hasExistingDraft })
    } else if (options.resetDefault && !hasExistingDraft) {
      resetComposeWorkspace()
    }
    showDraftNotification.value = hasExistingDraft
    draftReady.value = true
  } catch (failure) {
    draftLoadError.value = formatUiError(failure, 'writing.the-draft-was-not-saved-try-again')
  }
}

onMounted(async () => {
  await hydrateEntryState()
})

watch(() => route.name, async (nextName, previousName) => {
  if (nextName === 'Compose' && previousName && previousName !== 'Compose') {
    await hydrateEntryState({ resetDefault: true })
  }
})

watch(() => [route.query.topicId, route.query.taskType], async ([nextTopicId], [previousTopicId]) => {
  if (getRouteTopicId()) {
    await hydrateEntryState()
    return
  }
  if (route.name === 'Compose' && previousTopicId && !nextTopicId && !(await hasDraft())) {
    resetComposeWorkspace()
  }
})

watch([taskType, topicMode, selectedCategory], async ([nextTaskType, nextMode], [prevTaskType, prevMode]) => {
  if (isRestoringDraft.value) return
  restoreNotice.value = ''

  if (nextTaskType !== prevTaskType || nextMode !== prevMode) {
    clearSelectedTopic()
  }

  const normalizedCategory = normalizeWritingCategory(nextTaskType, selectedCategory.value)
  if (normalizedCategory !== selectedCategory.value) {
    selectedCategory.value = normalizedCategory
  }

  if (nextMode === 'bank') {
    await loadTopics(nextTaskType)
  } else {
    invalidateTopicRequests()
    topicError.value = ''
  }

  scheduleSave()
})

watch([content, selectedTopicId], () => {
  if (isRestoringDraft.value) return
  restoreNotice.value = ''
  scheduleSave()
})

watch([customTopicText, customChartFacts], () => {
  if (isRestoringDraft.value) return
  restoreNotice.value = ''
  scheduleSave()
})

async function loadTopics(type = taskType.value) {
  const requestId = topicsRequestGate.begin()
  const category = selectedCategory.value

  topicLoading.value = true
  topicError.value = ''
  topicsList.value = []

  try {
    const filters = { type }
    if (category) {
      filters.category = category
    }

    const result = await topicsApi.list(filters, { page: 1, limit: 500 })
    if (!topicsRequestGate.isCurrent(requestId)) {
      return
    }

    topicsList.value = Array.isArray(result.data) ? result.data : []
    const requestedTopicId = selectedTopicId.value
    if (!requestedTopicId || selectedTopic.value?.id === requestedTopicId) return

    const topic = topicsList.value.find((item) => item.id === requestedTopicId) ?? await topicsApi.get(requestedTopicId)
    if (!topicsRequestGate.isCurrent(requestId) || selectedTopicId.value !== requestedTopicId) return
    if (topic?.type === type) {
      selectedTopic.value = topic
    } else {
      clearSelectedTopic()
    }
  } catch (loadError) {
    if (!topicsRequestGate.isCurrent(requestId)) {
      return
    }
    console.error(t('writing.could-not-load-the-question-bank'), loadError)
    topicError.value = loadError?.message
      ? t('writing.could-not-load-the-question-bank-2', { p0: (loadError.message) })
      : t('writing.could-not-load-the-question-bank-try')
    topicsList.value = []
    if (!selectedTopic.value) clearSelectedTopic()
  } finally {
    if (topicsRequestGate.isCurrent(requestId)) {
      topicLoading.value = false
    }
  }
}

async function hydrateFromPracticeAssetQuery(options = {}) {
  const topicId = getRouteTopicId()
  if (!topicId) {
    return
  }

  try {
    isRestoringDraft.value = true
    const rawTaskType = Array.isArray(route.query.taskType)
      ? route.query.taskType[0]
      : route.query.taskType
    const normalizedTaskType = String(rawTaskType || '').trim().toLowerCase()
    taskType.value = normalizedTaskType === 'task1' ? 'task1' : 'task2'
    topicMode.value = 'bank'
    selectedCategory.value = ''
    selectedTopic.value = null
    selectedTopicId.value = topicId
    await loadTopics(taskType.value)
  } finally {
    isRestoringDraft.value = false
  }

  if (!options.preserveExistingDraft) {
    scheduleSave()
  }
}

async function resolveDraftChoice(action) {
  if (draftBusy.value) return
  draftBusy.value = true
  draftLoadError.value = ''
  try {
    await action()
  } catch (failure) {
    draftLoadError.value = formatUiError(failure, 'writing.the-draft-was-not-saved-try-again')
  } finally {
    draftBusy.value = false
  }
}

function handleRecoverDraft() {
  return resolveDraftChoice(recoverDraft)
}

async function recoverDraft() {
  const draft = await loadDraft()
  if (!draft) {
    showDraftNotification.value = false
    return
  }

  isRestoringDraft.value = true
  let nextRestoreNotice = ''
  taskType.value = draft.task_type || 'task2'
  topicMode.value = draft.topic_mode || 'free'
  selectedCategory.value = normalizeWritingCategory(draft.task_type || 'task2', draft.category || '')
  customTopicText.value = draft.topic_text || ''
  customChartFacts.value = draft.chart_facts || ''
  content.value = draft.content || ''
  selectedTopic.value = null
  selectedTopicId.value = draft.topic_id || null

  if (draft.topic_mode === 'bank') {
    await loadTopics(draft.task_type || 'task2')
    if (draft.topic_id !== null && selectedTopicId.value === null) {
      topicMode.value = 'free'
      selectedCategory.value = ''
      customTopicText.value = draft.topic_text || ''
      nextRestoreNotice = draft.topic_text
        ? t('writing.the-question-linked-to-this-draft-is')
        : t('writing.the-question-linked-to-this-draft-is-2')
    }
  }

  await nextTick()
  restoreNotice.value = nextRestoreNotice
  isRestoringDraft.value = false
  showDraftNotification.value = false
  releaseAutoSave()
  scheduleSave()
}

async function handleDiscardDraft() {
  await resolveDraftChoice(async () => {
    await clearDraft()
    showDraftNotification.value = false
    restoreNotice.value = ''
    // Whatever was typed while the banner was open is now the learner's draft.
    releaseAutoSave()
    scheduleSave()
  })
}

function handlePickTopic(topic) {
  selectedTopic.value = topic
  selectedTopicId.value = String(topic.id)
  restoreNotice.value = ''
  showTopicPicker.value = false
}

async function handleSubmit() {
  if (!canSubmit.value) return

  const submitBlockReason = getSubmitBlockReason()
  if (submitBlockReason) {
    error.value = submitBlockReason
    return
  }

  const topic = topicMode.value === 'bank' ? selectedTopic.value : null
  showChartFactsNotice.value = Boolean(
    taskType.value === 'task1' && topic && (topic.image_path || topic.image_url)
    && !topic.chart_facts?.trim() && !acknowledgedChartTopics.has(topic.id)
  )
  if (showChartFactsNotice.value) acknowledgedChartTopics.add(topic.id)
  if (isWordCountLow.value || showChartFactsNotice.value) {
    showConfirmDialog.value = true
    return
  }

  await submitEssay()
}

async function confirmSubmit() {
  showConfirmDialog.value = false
  await submitEssay()
}

async function submitEssay() {
  if (!canSubmit.value) return

  if (document.activeElement?.matches('.practice-shell textarea')) document.activeElement.blur()
  isSubmitting.value = true
  error.value = ''
  restoreNotice.value = ''

  try {
    // A blocked navigation after a successful submit may be retried without
    // creating a second attempt or starting a second assessment.
    if (evaluationTarget) return await router.push(evaluationTarget)
    await nextTick()
    const submittedDraft = await prepareSubmission()
    if (!submittedDraft) {
      error.value = saveError.value || t('writing.the-draft-was-not-saved-try-again')
      return
    }
    const reason = getSubmitBlockReason()
    if (reason) {
      error.value = reason
      return
    }
    const bankTopic = topicMode.value === 'bank' ? selectedTopic.value : null
    const bankTopicId = bankTopic?.id ?? null
    if (topicMode.value === 'bank' && bankTopicId === null) {
      error.value = t('writing.the-selected-question-is-no-longer-available')
      return
    }
    const attemptMode = writingTopicModeToAttemptMode(topicMode.value)
    const payload = {
      task_type: taskType.value,
      topic_id: bankTopicId,
      topic_text: topicMode.value === 'free' ? customTopicText.value.trim() : (selectedTopicText.value || ''),
      content: content.value.trim(),
      word_count: wordCount.value
    }
    const result = await evaluate.start({
      sessionId: resumeAttemptId || undefined,
      task_type: payload.task_type,
      mode: attemptMode,
      topic_id: payload.topic_id,
      // Bank and free both need the prompt text for AI + history/result topic display.
      topic_text: payload.topic_text,
      chart_facts: taskType.value === 'task1' && topicMode.value === 'free' ? customChartFacts.value : null,
      useCurrentCatalogChart: taskType.value === 'task1' && bankTopicId !== null,
      expectedCatalogChart: taskType.value === 'task1' && bankTopic?.updated_at
        ? { topicId: bankTopic.id, updatedAt: bankTopic.updated_at }
        : undefined,
      content: payload.content,
      word_count: payload.word_count,
      durationMs: activeTime.read()
    })

    evaluationTarget = {
      name: 'Evaluating',
      params: { sessionId: result.sessionId }
    }
    if (resumeAttemptId) stopAutoSave()
    else await clearSubmittedDraft(submittedDraft).catch((discardError) => {
      console.error('[Draft] clearing submitted draft failed:', discardError)
    })
    await router.push(evaluationTarget)
  } catch (err) {
    console.error(t('writing.submission-failed'), err)
    if (err?.attemptId) {
      if (resumeAttemptId) stopAutoSave()
      evaluationTarget = { name: 'Evaluating', params: { sessionId: err.attemptId }, query: { startError: err.code || 'start_failed' } }
      await router.push(evaluationTarget)
      return
    }
    if (err?.code === 'writing.topic_changed') {
      clearSelectedTopic()
      await loadTopics()
    }
    // Prefer startEvaluation Chinese message over bare code mapping
    error.value = resolveApiErrorMessage(err, 'start_failed')
  } finally {
    isSubmitting.value = false
  }
}
</script>

<style scoped>
/* Compose: task and prompt on the left, the essay on the right. Surfaces and controls come from the design system. */
.compose-page { display: grid; gap: var(--anth-space-6); min-width: 0; }
.atlas-paper .compose-page > .page-header {
  margin-bottom: 0;
  padding-top: 0;
  padding-bottom: var(--anth-space-4);
}

.practice-shell {
  display: grid;
  grid-template-columns: minmax(320px, 0.82fr) minmax(0, 1.18fr);
  align-items: start;
  min-width: 0;
}

.practice-left {
  display: grid;
  gap: var(--anth-space-5);
  min-width: 0;
  padding-right: 40px;
}

.compose-editor {
  display: flex;
  flex-direction: column;
  gap: var(--anth-space-3);
  min-width: 0;
  padding-left: 40px;
  border-left: 1px solid var(--anth-rule);
}

.compose-meta span + span::before { content: "·"; margin: 0 8px; }

.draft-banner { display: flex; align-items: center; justify-content: space-between; gap: var(--anth-space-5); }
.draft-banner__copy { display: grid; gap: 2px; min-width: 0; }
.draft-banner__copy p { margin: 0; color: var(--anth-ink-soft); font-size: var(--anth-text-small-size); }
.draft-banner__actions,
.editor-actions { display: flex; align-items: center; gap: var(--anth-space-2); }

.config-toolbar { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: var(--anth-space-4); }
.config-section { display: grid; gap: 6px; min-width: 0; }

.prompt-content,
.prompt-selected { display: grid; gap: var(--anth-space-3); }
.prompt-selected { padding-top: var(--anth-space-3); border-top: 1px solid var(--anth-rule); }

/* Topic field: a button that shows the chosen topic as a compact card and opens the picker. */
.topic-picker-field {
  display: flex;
  align-items: center;
  gap: var(--anth-space-3);
  width: 100%;
  min-width: 0;
  min-height: 64px;
  padding: var(--anth-space-3) var(--anth-space-4);
  border: 1px solid var(--anth-field-border);
  border-radius: var(--anth-radius-card);
  background: var(--anth-surface-raised);
  box-shadow: var(--anth-field-shadow);
  color: var(--anth-ink);
  font: inherit;
  text-align: left;
  cursor: pointer;
  transition: border-color var(--anth-duration-fast) var(--anth-ease), box-shadow var(--anth-duration-fast) var(--anth-ease);
}
.topic-picker-field:hover { border-color: var(--anth-rule-hover-strong); }
.topic-picker-field:focus-visible { outline: none; border-color: var(--anth-accent); box-shadow: var(--anth-halo-accent); }
.topic-picker-field__body { display: grid; flex: 1 1 auto; gap: var(--anth-space-2); min-width: 0; }
.topic-picker-field__tags { display: flex; flex-wrap: wrap; gap: var(--anth-space-1); min-width: 0; }
.topic-picker-field__title {
  display: -webkit-box;
  overflow: hidden;
  color: var(--anth-ink);
  font-family: var(--anth-font-serif);
  font-size: var(--anth-text-body-size);
  line-height: var(--anth-text-body-line);
  overflow-wrap: anywhere;
  -webkit-box-orient: vertical;
  -webkit-line-clamp: 2;
}
.topic-picker-field__placeholder { flex: 1 1 auto; color: var(--anth-ink-faint); }
.topic-picker-field__action {
  flex: 0 0 auto;
  color: var(--anth-accent);
  font-size: var(--anth-text-small-size);
  font-weight: var(--anth-weight-medium);
}

.prompt-text { margin: 0; max-width: var(--anth-measure); white-space: pre-wrap; }
.prompt-image { margin: 0; padding-top: var(--anth-space-3); }
.prompt-image img { display: block; max-width: 100%; max-height: 300px; margin: 0 auto; }
.topic-status { color: var(--anth-ink-muted); font-size: var(--anth-text-small-size); }
.topic-status--error { color: var(--anth-danger); }


.editor-head {
  display: flex;
  align-items: flex-end;
  justify-content: space-between;
  gap: var(--anth-space-3);
  padding-bottom: var(--anth-space-3);
  border-bottom: 1px solid var(--anth-ink);
}
.editor-head h2,
.word-meta { margin: 0; }
.word-meta { color: var(--anth-ink-muted); font-size: var(--anth-text-small-size); }
.editor-notices { display: grid; gap: 4px; }

/* Editor card: essay and footer share one raised surface. No overflow clipping here, so the footer can stick. */
.editor-card {
  display: flex;
  flex-direction: column;
  border: var(--border-width-thin) solid var(--border-ink);
  border-radius: var(--anth-radius-card);
  background: var(--anth-surface-raised);
  transition: border-color var(--anth-duration-fast) var(--anth-ease);
}
.editor-card:focus-within {
  outline: 2px solid var(--accent-vermilion);
  outline-offset: 2px;
}

/* The essay and its footer share a single paper surface. */
.editor-card .essay-input {
  min-height: 460px;
  padding: var(--anth-space-5) var(--anth-space-6);
  border: 0;
  border-radius: var(--anth-radius-card) var(--anth-radius-card) 0 0;
  background: transparent;
  box-shadow: none;
  color: var(--anth-ink);
  font-family: var(--anth-font-sans);
  resize: vertical;
}

/* Footer: sticks to the viewport bottom inside the card, hairline above, rounded bottom corners. */
.editor-footer {
  position: sticky;
  bottom: 0;
  z-index: var(--anth-z-sticky);
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: var(--anth-space-4);
  padding: var(--anth-space-3) var(--anth-space-6);
  border-top: 1px solid var(--anth-rule);
  border-radius: 0 0 var(--anth-radius-card) var(--anth-radius-card);
  background: var(--anth-surface-raised);
}

.word-status {
  display: flex;
  align-items: baseline;
  gap: 4px;
  margin: 0;
  color: var(--anth-ink-muted);
  font-size: var(--anth-text-small-size);
}
.word-status strong { color: var(--anth-ink-strong); font-size: var(--anth-text-body-size); font-weight: var(--anth-weight-semibold); }
.word-status .is-warning { color: var(--anth-warning); }

.prompt-fold { display: none; }

/* Small windows: still task and prompt beside the essay, with the essay sized to the window. */
@media (max-width: 1100px), (max-height: 800px) {
  .compose-page { gap: var(--anth-space-3); }
  .atlas-paper .compose-page > .page-header { padding-bottom: var(--anth-space-2); }
  .practice-shell { grid-template-columns: minmax(280px, 0.75fr) minmax(0, 1.25fr); }
  .practice-left { gap: var(--anth-space-3); padding-right: var(--anth-space-4); }
  .compose-editor { gap: var(--anth-space-2); padding-left: var(--anth-space-4); }
  .config-toolbar { gap: var(--anth-space-2); }
  .editor-head { padding-bottom: var(--anth-space-1); }
  .editor-card .essay-input { min-height: clamp(160px, calc(100dvh - 330px), 460px); padding: var(--anth-space-4); }
  .editor-footer { gap: var(--anth-space-2); padding: var(--anth-space-2) var(--anth-space-4); }
  .editor-footer .word-status { flex-wrap: wrap; }
}

/* Too narrow for two columns: config on one row, a prompt that folds, then the essay. */
@media (max-width: 899px) {
  .practice-shell { grid-template-columns: minmax(0, 1fr); gap: var(--anth-space-3); }
  .practice-left { padding-right: 0; }
  .compose-editor { padding-left: 0; border-left: 0; }
  .config-toolbar { display: flex; flex-wrap: wrap; }
  .config-section > .field-label { position: absolute; width: 1px; height: 1px; overflow: hidden; clip-path: inset(50%); }
  .prompt-card { display: grid; gap: var(--anth-space-2); max-height: 30dvh; overflow-y: auto; }
  .prompt-fold { display: inline-flex; justify-self: end; }
  .prompt-card.is-folded > :not(.prompt-fold) { display: none; }
  .editor-card .essay-input { min-height: clamp(160px, 34dvh, 360px); }
}

@media (max-width: 640px) {
  .draft-banner,
  .editor-footer { flex-direction: column; align-items: stretch; }
  .draft-banner__actions,
  .editor-actions { justify-content: space-between; }
  .editor-card .essay-input { min-height: 360px; padding: var(--anth-space-4); }
  .editor-footer { padding: var(--anth-space-3) var(--anth-space-4); }
}
</style>
