<template>
  <div class="topic-manage-page workspace">
    <LibrarySearchCard :search-label="t('writing.search-questions')">
      <template #heading>
        <p class="page-header-kicker">{{ t('writing.question-bank-writing') }}</p>
        <h1>{{ t('writing.writing-question-bank') }}</h1>
      </template>
      <template #search>
        <input
          id="topic-search"
          ref="topicSearch"
          v-model.trim="searchKeyword"
          type="text"
          class="input"
          :placeholder="t('writing.search-questions-or-keywords')"
          :aria-label="t('writing.search-questions')"
        />
      </template>
      <div class="topic-controls">
        <div class="topic-filter-bar" role="group" :aria-label="t('writing.question-filters')">
          <div id="topic-filter-type" class="segmented topic-type-filter" role="group" :aria-label="t('writing.task-type')">
            <button
              v-for="option in TYPE_FILTER_OPTIONS"
              :key="option.value"
              type="button"
              class="segmented-item"
              :class="{ active: filters.type === option.value }"
              :aria-pressed="filters.type === option.value ? 'true' : 'false'"
              @click="filters.type = option.value"
            >
              {{ option.label }}
            </button>
          </div>

          <select id="topic-filter-category" v-model="filters.category" class="select topic-filter-select" :aria-label="t('writing.question-category')">
            <option value="">{{ t('writing.all-categories') }}</option>
            <optgroup v-for="group in filterCategoryGroups" :key="group.type" :label="group.label">
              <option v-for="option in group.options" :key="option.value" :value="option.value">
                {{ option.label }}
              </option>
            </optgroup>
          </select>

          <select id="topic-filter-difficulty" v-model.number="filters.difficulty" class="select topic-filter-select" :aria-label="t('writing.difficulty')">
            <option :value="0">{{ t('writing.all-levels') }}</option>
            <option :value="1">{{ t('writing.1-beginner') }}</option>
            <option :value="2">{{ t('writing.2-basic') }}</option>
            <option :value="3">{{ t('writing.3-intermediate') }}</option>
            <option :value="4">{{ t('writing.4-challenging') }}</option>
            <option :value="5">{{ t('writing.5-expert') }}</option>
          </select>

          <button v-if="hasActiveFilters" class="btn btn-ghost btn-sm topic-filter-reset" type="button" @click="resetFilters">
            {{ t('writing.reset') }}
          </button>
          <span class="section-meta" role="status">{{ t('writing.total') }} <span class="t-num">{{ displayCount }}</span> {{ t('writing.questions') }}</span>
        </div>
        <div class="page-header-actions header-actions topic-library-actions" data-tour="library-topic-actions">
          <WritingTopicPicker @choose="openImportedTopic" />
          <button class="btn btn-secondary btn-warm-sand" type="button" @click="showImportDialog = true">
            {{ t('writing.bulk-import') }}
          </button>
          <button class="btn btn-primary btn-brand" type="button" @click="openEditor()">
            {{ t('writing.new-question') }}
          </button>
        </div>
      </div>
      <div v-if="pageMessage.message" :class="['inline-message', `inline-message-${pageMessage.type}`]" role="status">
        {{ pageMessage.message }}
      </div>
    </LibrarySearchCard>

    <section class="topic-main">
      <div class="scroll-region">
        <div v-if="loading" class="empty-state" role="status">
          <span class="topic-spinner" aria-hidden="true"></span>
          <p class="empty-state-desc">{{ t('writing.loading-the-question-bank') }}</p>
        </div>

        <MascotState
          v-else-if="filteredTopics.length === 0"
          :kind="hasActiveFilters || searchKeyword ? 'no-results' : 'empty'"
          :title="t('writing.no-questions')"
          :desc="t('writing.manage-no-questions-help')"
        >
          <button class="btn btn-primary btn-brand empty-state-action" type="button" @click="openEditor()">
            {{ t('writing.create-the-first-question') }}
          </button>
        </MascotState>

        <template v-else>
        <div class="topic-grid">
          <article v-for="topic in filteredTopics" :key="topic.id" :class="['topic-card', { 'has-thumb': hasThumb(topic) }]">
            <div class="topic-card__main">
            <div v-if="hasThumb(topic)" class="topic-thumb">
              <img :src="topic.image_url" loading="lazy" :alt="topic.category" />
            </div>

            <div class="topic-card__body">
              <div class="topic-card__top">
                <div class="topic-tags">
                  <span :class="['tag', topic.type === 'task2' ? 'tag-info' : 'tag-accent']">
                    {{ topic.type === 'task1' ? 'Task 1' : 'Task 2' }}
                  </span>
                  <span class="tag tag-neutral">{{ getCategoryLabel(topic.category) }}</span>
                </div>
                <span class="topic-difficulty" role="img" :aria-label="t('writing.difficulty-5', { p0: (topic.difficulty || 0) })">
                  <span
                    v-for="dot in 5"
                    :key="dot"
                    class="topic-difficulty__dot"
                    :class="{ 'is-filled': dot <= (topic.difficulty || 0) }"
                    aria-hidden="true"
                  ></span>
                </span>
              </div>
              <div class="topic-title">{{ renderTitle(topic.title_json) }}</div>
            </div>
            </div>

            <footer class="topic-card__footer">
              <div class="topic-card__meta">
                <span class="t-num">{{ t('writing.practised') }} {{ topic.usage_count || 0 }} {{ t('writing.times') }}</span>
                <span v-if="topic.is_official" class="tag tag-neutral">{{ t('writing.official') }}</span>
              </div>
              <div class="topic-card__actions">
                <button class="btn btn-secondary btn-sm practice" type="button" @click="startWriting(topic)">{{ t('writing.start-writing') }}</button>
                <button class="btn btn-ghost btn-sm edit" type="button" :title="t('writing.edit')" @click="openEditor(topic)">{{ t('writing.edit') }}</button>
                <button
                  class="btn btn-danger-ghost btn-sm delete"
                  type="button"
                  :title="topic.is_official ? t('writing.official-questions-are-protected-from-deletion') : t('writing.delete')"
                  :disabled="topic.is_official"
                  aria-haspopup="dialog"
                  @click="deleteTopic(topic, $event.currentTarget)"
                >{{ t('writing.delete') }}</button>
              </div>
            </footer>
          </article>
        </div>
        <div v-if="hasMore" ref="sentinel" class="topic-list-foot" role="status">{{ t('writing.loading-more') }}</div>
        <p v-else-if="total > PAGE_SIZE" class="topic-list-foot">{{ t('writing.all-questions-loaded') }}</p>
        </template>
      </div>
    </section>

    <!-- 编辑器弹窗 -->
    <div v-if="showEditor" class="dialog-overlay" @click.self="closeEditor">
      <div class="dialog dialog-lg editor-dialog" role="dialog" aria-modal="true" aria-labelledby="topic-editor-title">
        <header class="dialog-header">
          <h3 id="topic-editor-title">{{ editingTopic ? t('writing.edit-question') : t('writing.add-a-question') }}</h3>
        </header>

        <div class="dialog-body">
          <div class="topic-form">
            <div class="field">
              <span class="field-label" id="topic-editor-type-label">{{ t('writing.task-type') }}</span>
              <div class="segmented" role="radiogroup" aria-labelledby="topic-editor-type-label">
                <label class="segmented-item" :class="{ active: editorForm.type === 'task1' }">
                  <input type="radio" v-model="editorForm.type" value="task1" />
                  <span>{{ t('writing.task-1-report') }}</span>
                </label>
                <label class="segmented-item" :class="{ active: editorForm.type === 'task2' }">
                  <input type="radio" v-model="editorForm.type" value="task2" />
                  <span>{{ t('writing.task-2-essay') }}</span>
                </label>
              </div>
            </div>

            <div class="topic-form__row">
              <div class="field">
                <label class="field-label" for="topic-editor-category">{{ t('writing.question-category') }}</label>
                <select id="topic-editor-category" v-model="editorForm.category" required class="select">
                  <option value="">{{ t('writing.choose-a-category') }}</option>
                  <optgroup v-for="group in editorCategoryGroups" :key="group.type" :label="group.label">
                    <option v-for="option in group.options" :key="option.value" :value="option.value">
                      {{ option.label }}
                    </option>
                  </optgroup>
                </select>
              </div>

              <div class="field">
                <span class="field-label" id="topic-editor-difficulty-label">{{ t('writing.difficulty-level') }}</span>
                <div class="topic-stars" role="group" aria-labelledby="topic-editor-difficulty-label">
                  <button
                    v-for="star in 5"
                    :key="star"
                    type="button"
                    class="topic-star"
                    :class="{ active: star <= editorForm.difficulty }"
                    @click="editorForm.difficulty = star"
                    :aria-label="t('writing.set-difficulty-5', { p0: (star) })"
                  >{{ star }}</button>
                </div>
              </div>
            </div>

            <div class="field">
              <label class="field-label" for="topic-editor-title">{{ t('writing.question-description') }}</label>
              <textarea
                id="topic-editor-title"
                v-model="editorForm.title"
                rows="6"
                :placeholder="t('writing.enter-the-full-question')"
                class="textarea"
              ></textarea>
            </div>

            <div v-if="editorForm.type === 'task1'" class="field">
              <label for="topic-editor-chart-facts">{{ t('writing.chart-data') }}</label>
              <textarea
                id="topic-editor-chart-facts"
                v-model="editorForm.chartFacts"
                class="textarea"
                rows="4"
                maxlength="2000"
                :placeholder="t('writing.enter-the-figures-and-trends-from-the')"
              ></textarea>
            </div>

            <div v-if="editorForm.type === 'task1'" class="field">
              <span class="field-label" id="topic-editor-image-label">{{ t('writing.question-image') }}</span>
              <div
                class="image-uploader"
                role="button"
                tabindex="0"
                aria-labelledby="topic-editor-image-label"
                :class="{ 'has-image': editorForm.imagePreview }"
                @click="triggerFileInput"
                @keydown.enter.space.prevent="triggerFileInput"
              >
                <div v-if="editorForm.imagePreview" class="preview-container">
                  <img :src="editorForm.imagePreview" :alt="t('writing.question-image-preview')" />
                  <button class="btn btn-secondary btn-sm btn-icon remove-btn" type="button" :aria-label="t('writing.remove-image')" @click.stop="removeImage">✕</button>
                </div>
                <p v-else>{{ t('writing.upload-an-image-png-jpg-or-webp') }}</p>
              </div>
              <input
                ref="fileInput"
                type="file"
                accept="image/png,image/jpeg,image/jpg"
                @change="handleFileSelect"
                hidden
              />
            </div>

            <div v-if="editorError" class="inline-message inline-message-error" role="alert">
              {{ editorError }}
            </div>
          </div>
        </div>

        <footer class="dialog-footer dialog-actions">
          <button class="btn btn-secondary btn-warm-sand" type="button" @click="closeEditor">{{ t('writing.cancel') }}</button>
          <button class="btn btn-primary btn-brand" type="button" @click="saveTopic" :disabled="!isEditorValid">
            {{ editingTopic ? t('writing.save-changes') : t('writing.create-question') }}
          </button>
        </footer>
      </div>
    </div>

    <!-- 批量导入弹窗 -->
    <div v-if="showImportDialog" class="dialog-overlay" @click.self="closeImportDialog">
      <div class="dialog dialog-lg" role="dialog" aria-modal="true" aria-labelledby="topic-import-title">
        <header class="dialog-header">
          <h3 id="topic-import-title">{{ t('writing.bulk-import-questions') }}</h3>
        </header>

        <div class="dialog-body">
          <div class="topic-form">
            <p class="topic-hint">{{ t('writing.upload-a-json-file-in-the-required') }}</p>

            <div class="topic-drop">
              <input
                type="file"
                accept=".json"
                @change="handleImportFile"
                ref="importFileInput"
                :aria-label="t('writing.select-a-json-file')"
              />
              <p>{{ t('writing.choose-file') }}</p>
            </div>

            <div v-if="importPreview" class="topic-hint">
              {{ t('writing.ready-to-import') }} <strong>{{ importPreview.length }}</strong> {{ t('writing.questions') }}
            </div>

            <div v-if="importError" class="inline-message inline-message-error" role="alert">
              {{ importError }}
            </div>
          </div>
        </div>

        <footer class="dialog-footer dialog-actions">
          <button class="btn btn-secondary btn-warm-sand" type="button" @click="closeImportDialog">{{ t('writing.cancel') }}</button>
          <button class="btn btn-primary btn-brand" type="button" @click="confirmImport" :disabled="!importPreview">
            {{ t('writing.confirm-import') }}
          </button>
        </footer>
      </div>
    </div>

    <!-- 删除确认 -->
    <dialog
      v-if="deleteTarget"
      ref="deleteDialog"
      class="dialog-overlay topic-delete-overlay"
      role="alertdialog"
      aria-modal="true"
      aria-labelledby="topic-delete-title"
      aria-describedby="topic-delete-message"
      :aria-busy="deleting"
      @keydown.tab.prevent="cycleDeleteAction"
      @cancel.prevent="closeDeleteDialog"
      @click.self="closeDeleteDialog"
    >
      <div class="dialog dialog-sm">
        <header class="dialog-header">
          <h3 id="topic-delete-title">{{ t('writing.delete-question') }}</h3>
        </header>
        <div class="dialog-body">
          <div class="topic-form">
            <p id="topic-delete-message" class="topic-hint">{{ t('writing.delete-this-question-related-historical-attempts-will', { title: deleteTarget.title }) }}</p>
          </div>
        </div>
        <footer class="dialog-footer dialog-actions">
          <button ref="deleteCancel" class="btn btn-secondary btn-warm-sand" type="button" autofocus :disabled="deleting" @click="closeDeleteDialog">{{ t('writing.cancel') }}</button>
          <button ref="deleteConfirm" class="btn btn-danger" type="button" :disabled="deleting" @click="confirmDeleteTopic">{{ t('writing.confirm-deletion') }}</button>
        </footer>
      </div>
    </dialog>
  </div>
</template>

<script setup>
import { t } from '../i18n/index.js'
import MascotState from '@/components/mascot/MascotState.vue'
import WritingTopicPicker from '../../../../plug/idictation/WritingTopicPicker.vue'
import { ref, computed, nextTick, onMounted, watch, onBeforeUnmount } from 'vue'
import LibrarySearchCard from '@/components/library/LibrarySearchCard.vue'
import { useInfiniteScroll } from '@/composables/useInfiniteScroll.js'
import { useRoute, useRouter } from 'vue-router'
import { topics as topicsApi } from '@/api/client.js'
import { debounce } from '@/utils/debounce.js'
import { createRequestGate } from '@/utils/request-gate.js'
import { renderTopicTitle, extractTextFromTiptap } from '@/utils/tiptap-text.js'
import { getWritingCategoryLabel, getWritingCategoryOptions } from '@/utils/writing-categories.js'

// 状态
const loading = ref(false)
const topicsList = ref([])
const total = ref(0)
const pageMessage = ref({ type: 'info', message: '' })
// Continuous scrolling: batches come from the SQLite pager, appended on demand.
const PAGE_SIZE = 24
const loadingMore = ref(false)
const sentinel = ref(null)
let nextPage = 1
const route = useRoute()
// Dashboard "浏览" links arrive as ?type=task1|task2; read it before the first load.
function taskTypeFromRoute() {
  const raw = Array.isArray(route.query.type) ? route.query.type[0] : route.query.type
  return raw === 'task1' || raw === 'task2' ? raw : ''
}
const filters = ref({
  type: taskTypeFromRoute(),
  category: '',
  difficulty: 0
})

// 编辑器
const showEditor = ref(false)
const editingTopic = ref(null)
const editorForm = ref({
  type: 'task1',
  category: '',
  difficulty: 3,
  title: '',
  imageFile: null,
  imagePreview: null,
  chartFacts: '',
  imageRemoved: false
})
const editorError = ref('')
const fileInput = ref(null)

// 导入
const showImportDialog = ref(false)
const importPreview = ref(null)
const importError = ref('')
const importFileInput = ref(null)
const topicsRequestGate = createRequestGate()
const searchKeyword = ref('')
const topicSearch = ref(null)
const deleteDialog = ref(null)
const deleteTarget = ref(null)
const deleteCancel = ref(null)
const deleteConfirm = ref(null)
const deleting = ref(false)
const router = useRouter()
const getCategoryLabel = getWritingCategoryLabel
const renderTitle = renderTopicTitle
const TYPE_FILTER_OPTIONS = Object.freeze([
  { value: '', get label() { return t('writing.all') } },
  { value: 'task1', label: 'Task 1' },
  { value: 'task2', label: 'Task 2' }
])
const FILTER_GROUP_LABELS = Object.freeze({
  task1: 'Task 1',
  task2: 'Task 2'
})
const EDITOR_GROUP_LABELS = Object.freeze({
  task1: t('writing.task-1-type'),
  task2: t('writing.task-2-topic')
})

// 计算属性
// Search/filter/paging are SQLite queries. Filtering only the current Vue
// page was both incomplete and a second topic-bank implementation.
const filteredTopics = computed(() => topicsList.value)
const displayCount = computed(() => total.value)
const hasMore = computed(() => !loading.value && topicsList.value.length > 0 && topicsList.value.length < total.value)
const hasActiveFilters = computed(() => (
  Boolean(filters.value.type)
  || Boolean(filters.value.category)
  || Number(filters.value.difficulty || 0) > 0
))
const filterCategoryGroups = computed(() => {
  const types = filters.value.type ? [filters.value.type] : ['task1', 'task2']
  return types.map((type) => ({
    type,
    label: FILTER_GROUP_LABELS[type] || type,
    options: getWritingCategoryOptions(type)
  }))
})
const editorCategoryGroups = computed(() => {
  const type = editorForm.value.type
  if (!type) return []
  return [{
    type,
    label: EDITOR_GROUP_LABELS[type] || type,
    options: getWritingCategoryOptions(type)
  }]
})

const isEditorValid = computed(() => {
  return editorForm.value.type && 
         editorForm.value.category && 
         editorForm.value.difficulty > 0 && 
         editorForm.value.title.trim().length > 0
})

function activeFilterQuery() {
  const activeFilters = {}
  if (filters.value.type) activeFilters.type = filters.value.type
  if (filters.value.category) activeFilters.category = filters.value.category
  if (filters.value.difficulty > 0) activeFilters.difficulty = filters.value.difficulty
  if (searchKeyword.value) activeFilters.search = searchKeyword.value
  return activeFilters
}

async function fetchTopicPage(page) {
  const result = await topicsApi.list(activeFilterQuery(), { page, limit: PAGE_SIZE })
  if (!Array.isArray(result?.data)) {
    throw new Error(t('writing.the-question-bank-returned-an-invalid-response'))
  }
  return {
    items: result.data.map((topic) => ({
      ...topic,
      image_url: safeTopicImageUrl(topic.image_url || topic.image_path)
    })),
    total: Number.isFinite(Number(result?.total)) ? Number(result.total) : result.data.length
  }
}

// 从头加载（首次、筛选变化、新建/删除/导入后）。begin() 作废所有在途请求。
async function loadTopics() {
  const requestId = topicsRequestGate.begin()
  loading.value = true
  loadingMore.value = false
  pageMessage.value = { type: 'info', message: '' }
  try {
    const first = await fetchTopicPage(1)
    if (!topicsRequestGate.isCurrent(requestId)) return
    nextPage = 2
    topicsList.value = first.items
    total.value = first.total
  } catch (error) {
    if (!topicsRequestGate.isCurrent(requestId)) return
    console.error(t('writing.could-not-load-questions'), error)
    topicsList.value = []
    total.value = 0
    pageMessage.value = {
      type: 'error',
      message: t('writing.could-not-load-questions-2', { p0: (error.message) })
    }
  } finally {
    if (topicsRequestGate.isCurrent(requestId)) {
      loading.value = false
      await nextTick()
      recheck()
    }
  }
}

async function loadMore() {
  if (loading.value || loadingMore.value || !hasMore.value) return
  const requestId = topicsRequestGate.begin()
  loadingMore.value = true
  try {
    const batch = await fetchTopicPage(nextPage)
    if (!topicsRequestGate.isCurrent(requestId)) return
    const seen = new Set(topicsList.value.map((topic) => topic.id))
    topicsList.value = [...topicsList.value, ...batch.items.filter((topic) => !seen.has(topic.id))]
    total.value = batch.total
    nextPage += 1
    await nextTick()
    recheck()
  } catch (error) {
    if (!topicsRequestGate.isCurrent(requestId)) return
    console.error(t('writing.could-not-load-questions'), error)
    pageMessage.value = {
      type: 'error',
      message: t('writing.could-not-load-questions-2', { p0: (error.message) })
    }
  } finally {
    if (topicsRequestGate.isCurrent(requestId)) loadingMore.value = false
  }
}

const { recheck } = useInfiniteScroll(sentinel, loadMore)

// 防抖版本的 loadTopics
const debouncedLoadTopics = debounce(loadTopics, 300)

// 重置筛选
function resetFilters() {
  filters.value = { type: '', category: '', difficulty: 0 }
}

function hasThumb(topic) {
  return Boolean(topic.image_url) && topic.type === 'task1'
}

// 练习入口：题目 ID 与任务类型交给写作页读取，卡片本身不是链接。
function startWriting(topic) {
  router.push({ name: 'Compose', query: { topicId: topic.id, taskType: topic.type } })
}

function openImportedTopic({ topicId, taskType }) {
  startWriting({ id: topicId, type: taskType })
}

// 打开编辑器
function openEditor(topic = null) {
  editingTopic.value = topic
  if (topic) {
    editorForm.value = {
      type: topic.type,
      category: topic.category,
      difficulty: topic.difficulty,
      title: extractTextFromTiptap(topic.title_json),
      imageFile: null,
      imagePreview: safeTopicImageUrl(topic.image_url || topic.image_path),
      chartFacts: topic.chart_facts || '',
      imageRemoved: false
    }
  } else {
    editorForm.value = {
      type: 'task1',
      category: '',
      difficulty: 3,
      title: '',
      imageFile: null,
      imagePreview: null,
      chartFacts: '',
      imageRemoved: false
    }
  }
  showEditor.value = true
  editorError.value = ''
}

function closeEditor() {
  showEditor.value = false
  editingTopic.value = null
  editorError.value = ''
}

// 保存题目
async function saveTopic() {
  if (!isEditorValid.value) return
  const isEditing = Boolean(editingTopic.value)

  try {
    let imagePath = editorForm.value.imageRemoved ? null : (editingTopic.value?.image_path || null)
    if (editorForm.value.imageFile) {
      imagePath = await readFileAsDataUrl(editorForm.value.imageFile)
    }

    // 构建题目数据
    const topicData = {
      type: editorForm.value.type,
      category: editorForm.value.category,
      difficulty: editorForm.value.difficulty,
      title_json: JSON.stringify({
        type: 'doc',
        content: [{
          type: 'paragraph',
          content: [{ type: 'text', text: editorForm.value.title }]
        }]
      }),
      image_path: imagePath,
      chart_facts: editorForm.value.type === 'task1' ? editorForm.value.chartFacts : null
    }

    if (editingTopic.value) {
      await topicsApi.update(editingTopic.value.id, topicData)
    } else {
      await topicsApi.create(topicData)
    }

    closeEditor()
    await loadTopics()
    pageMessage.value = { type: 'success', message: isEditing ? t('writing.question-updated') : t('writing.question-created') }
  } catch (error) {
    console.error(t('writing.could-not-save-the-question'), error)
    editorError.value = error.message
  }
}

// 删除题目
async function deleteTopic(topic, opener) {
  if (deleteTarget.value) return
  if (topic.is_official) {
    pageMessage.value = { type: 'error', message: t('writing.official-questions-are-protected-from-deletion-2') }
    return
  }
  deleteTarget.value = Object.freeze({
    id: topic.id,
    title: String(renderTitle(topic.title_json)).trim() || topic.id,
    opener
  })
  await nextTick()
  deleteDialog.value?.showModal()
  deleteCancel.value?.focus()
}

function cycleDeleteAction(event) {
  if (deleting.value) return
  const next = event.target === deleteCancel.value ? deleteConfirm.value : deleteCancel.value
  next?.focus()
}

async function closeDeleteDialog() {
  if (!deleteTarget.value || deleting.value) return
  const { opener } = deleteTarget.value
  deleteDialog.value?.close()
  deleteTarget.value = null
  await nextTick()
  // A successful deletion removes the opener from the list.
  const target = opener?.isConnected && !opener.disabled ? opener : topicSearch.value
  target?.focus({ preventScroll: true })
}

async function confirmDeleteTopic() {
  if (!deleteTarget.value || deleting.value) return
  const { id, title } = deleteTarget.value
  deleting.value = true
  try {
    const deleted = await topicsApi.delete(id)
    await loadTopics()
    if (pageMessage.value.type === 'error') return
    pageMessage.value = deleted
      ? { type: 'success', message: t('writing.question-deleted', { title }) }
      : { type: 'info', message: t('writing.question-already-removed', { title }) }
  } catch (error) {
    console.error(t('writing.could-not-delete-the-question'), error)
    pageMessage.value = { type: 'error', message: t('writing.deletion-failed', { title, p0: error.message }) }
  } finally {
    deleting.value = false
    await closeDeleteDialog()
  }
}

// 文件选择
function triggerFileInput() {
  fileInput.value?.click()
}

async function handleFileSelect(event) {
  const file = event.target.files[0]
  if (!file) return

  // 验证文件大小
  if (file.size > 5 * 1024 * 1024) {
    editorError.value = t('writing.the-image-must-be-no-larger-than')
    return
  }
  if (!['image/png', 'image/jpeg', 'image/webp'].includes(String(file.type || '').toLowerCase())) {
    editorError.value = t('writing.choose-a-png-jpg-or-webp-image')
    return
  }

  // 清理旧的预览 URL
  if (editorForm.value.imagePreview && editorForm.value.imagePreview.startsWith('blob:')) {
    URL.revokeObjectURL(editorForm.value.imagePreview)
  }

  editorForm.value.imageFile = file
  editorForm.value.imagePreview = URL.createObjectURL(file)
  editorForm.value.imageRemoved = false
}

function removeImage() {
  // 清理 URL
  if (editorForm.value.imagePreview && editorForm.value.imagePreview.startsWith('blob:')) {
    URL.revokeObjectURL(editorForm.value.imagePreview)
  }
  
  editorForm.value.imageFile = null
  editorForm.value.imagePreview = null
  editorForm.value.imageRemoved = true
  if (fileInput.value) fileInput.value.value = ''
}

// 批量导入
async function handleImportFile(event) {
  const file = event.target.files[0]
  if (!file) return

  // 限制文件大小（5MB）
  if (file.size > 5 * 1024 * 1024) {
    importError.value = t('writing.choose-a-file-no-larger-than-5')
    importPreview.value = null
    return
  }

  try {
    const text = await file.text()
    const data = JSON.parse(text)
    
    const topics = Array.isArray(data) ? data : data?.topics
    if (!Array.isArray(topics)) {
      throw new Error(t('writing.invalid-json-use-an-array-of-questions'))
    }

    // 限制条数（最多 500 条）
    if (topics.length > 500) {
      throw new Error(t('writing.this-file-contains-questions-you-can-import', { p0: (topics.length) }))
    }

    importPreview.value = topics
    importError.value = ''
  } catch (error) {
    importError.value = t('writing.could-not-parse-the-file') + error.message
    importPreview.value = null
  }
}

async function confirmImport() {
  if (!importPreview.value) return

  try {
    const result = await topicsApi.batchImport(importPreview.value)
    pageMessage.value = {
      type: 'success',
      message: t('writing.imported-questions', { p0: (result.success), p1: (result.failed > 0 ? `，失败 ${result.failed} 道` : '') })
    }
    closeImportDialog()
    await loadTopics()
  } catch (error) {
    importError.value = t('writing.import-failed') + error.message
  }
}

function closeImportDialog() {
  showImportDialog.value = false
  importPreview.value = null
  importError.value = ''
  if (importFileInput.value) {
    importFileInput.value.value = ''
  }
}

function readFileAsDataUrl(file) {
  return new Promise((resolve, reject) => {
    const reader = new FileReader()
    reader.onload = () => resolve(reader.result)
    reader.onerror = reject
    reader.readAsDataURL(file)
  })
}

function safeTopicImageUrl(value) {
  const image = String(value || '').trim()
  return /^data:image\/(?:png|jpeg|jpg|webp);base64,/i.test(image) ? image : null
}

// 筛选/搜索变化：立即作废在途分页请求，防抖后从头重载。
function reloadFromStart() {
  topicsRequestGate.invalidate()
  loadingMore.value = false
  debouncedLoadTopics()
}

watch(filters, reloadFromStart, { deep: true })
watch(searchKeyword, reloadFromStart)

// 初始化
onMounted(() => {
  loadTopics()
})

// 清理
onBeforeUnmount(() => {
  topicsRequestGate.invalidate()
  // 清理可能残留的 blob URL
  if (editorForm.value.imagePreview && editorForm.value.imagePreview.startsWith('blob:')) {
    URL.revokeObjectURL(editorForm.value.imagePreview)
  }
})
</script>

<style scoped>
/* Workspace layout only; look and frame come from styles/design-system/components. */
.topic-main {
  display: grid;
  grid-template-rows: minmax(0, 1fr);
  min-width: 0;
  min-height: 0;
}

.topic-main .scroll-region { padding: var(--anth-space-4) 0 var(--anth-space-6); }

.topic-controls,
.topic-filter-bar {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: var(--anth-space-2) var(--anth-space-3);
  min-width: 0;
}

.topic-library-actions { justify-content: flex-end; margin-inline-start: auto; }

.topic-type-filter { flex: 0 0 auto; max-width: 100%; }

.topic-filter-select { width: auto; min-width: 120px; max-width: 100%; }

.topic-filter-reset { flex: 0 0 auto; }

.topic-list-foot {
  margin: 0;
  padding: var(--anth-space-5) 0 var(--anth-space-2);
  color: var(--anth-ink-muted);
  font-size: var(--anth-text-small-size);
  text-align: center;
}

/* Practice cards: [thumbnail, task 1 only] [head + prompt] [footer: meta, actions]. */
.topic-grid {
  display: grid;
  grid-template-columns: repeat(auto-fill, minmax(min(300px, 100%), 1fr));
  gap: var(--anth-space-4);
}

.topic-card {
  /* Off-screen cards skip layout and paint; 190px is a typical card height. */
  content-visibility: auto;
  contain-intrinsic-size: auto 190px;
  display: flex;
  flex-direction: column;
  min-width: 0;
  overflow: hidden;
  border: 1px solid var(--anth-card-border);
  border-radius: var(--anth-radius-card);
  background: var(--anth-surface-raised);
  box-shadow: var(--anth-shadow-1);
  transition: transform var(--anth-duration-fast) var(--anth-ease), box-shadow var(--anth-duration-fast) var(--anth-ease);
}

@media (hover: hover) and (pointer: fine) {
  .topic-card:hover { transform: translateY(-2px); box-shadow: var(--anth-shadow-2); }
}

/* Main row: [task 1 thumbnail] [body]. Min height matches the thumbnail so
 * task 2 cards (no image) stay as tall as task 1 cards in the same row. */
.topic-card__main {
  display: flex;
  flex: 1 1 auto;
  min-height: 112px;
  min-width: 0;
}

.topic-thumb {
  flex: 0 0 112px;
  width: 112px;
  height: 112px;
  margin: var(--anth-space-4) 0 0 var(--anth-space-4);
  overflow: hidden;
  border: 1px solid var(--anth-rule);
  border-radius: 4px;
  background: var(--anth-surface-sunken);
}

.topic-thumb img {
  display: block;
  width: 100%;
  height: 100%;
  object-fit: cover;
}

.topic-card__body {
  display: grid;
  flex: 1 1 auto;
  align-content: start;
  gap: var(--anth-space-3);
  min-width: 0;
  padding: var(--anth-space-4) var(--anth-space-4) var(--anth-space-3);
}

.topic-card__top {
  display: flex;
  align-items: flex-start;
  justify-content: space-between;
  gap: var(--anth-space-2);
  min-width: 0;
}

.topic-tags { display: flex; flex-wrap: wrap; gap: var(--anth-space-1); min-width: 0; }

/* Difficulty: five dots, filled up to the topic's level. */
.topic-difficulty { display: inline-flex; flex-shrink: 0; gap: 3px; padding-top: 6px; }

.topic-difficulty__dot {
  width: 6px;
  height: 6px;
  border-radius: 50%;
  background: var(--anth-rule-strong);
}

.topic-difficulty__dot.is-filled { background: var(--anth-accent); }

/* Prompt text is prose: serif body-lg, three lines at most. */
.topic-title {
  display: -webkit-box;
  overflow: hidden;
  color: var(--anth-ink);
  font-family: var(--anth-font-serif);
  font-size: var(--anth-text-body-lg-size);
  line-height: var(--anth-text-body-lg-line);
  overflow-wrap: anywhere;
  -webkit-box-orient: vertical;
  -webkit-line-clamp: 3;
}

.topic-card__footer {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: space-between;
  gap: var(--anth-space-2) var(--anth-space-3);
  padding: var(--anth-space-3) var(--anth-space-4);
  border-top: 1px solid var(--anth-rule);
}

.topic-card__meta {
  display: inline-flex;
  align-items: center;
  gap: var(--anth-space-2);
  color: var(--anth-ink-soft);
  font-size: var(--anth-text-small-size);
}

.topic-card__actions {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: var(--anth-space-1);
  margin-left: auto;
}

/* Delete is quiet until the pointer or keyboard reaches it. */
.topic-card__actions .delete {
  color: var(--anth-ink-muted);
  border-color: transparent;
}

.topic-card__actions .delete:not(:disabled):hover,
.topic-card__actions .delete:not(:disabled):focus-visible {
  border-color: var(--anth-danger);
  color: var(--anth-danger);
}

.topic-delete-overlay {
  width: 100%;
  height: 100%;
  max-width: none;
  max-height: none;
  margin: 0;
  border: 0;
  box-sizing: border-box;
}

.topic-delete-overlay::backdrop { background: transparent; }
.topic-delete-overlay .topic-hint,
.topic-manage-page .inline-message { overflow-wrap: anywhere; }

/* Editor and import bodies. */
.topic-form { display: grid; gap: var(--anth-space-5); padding: var(--anth-space-2) 0 var(--anth-space-5); }
.topic-form__row { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: var(--anth-space-4); }
.topic-form__row > .field { min-width: 0; }

/* Difficulty stars: token-only squares, accent when set. */
.topic-stars { display: flex; gap: var(--anth-space-1); }

.topic-star {
  width: var(--anth-space-8);
  height: var(--anth-space-8);
  padding: 0;
  border: 1px solid var(--anth-rule-strong);
  border-radius: var(--anth-radius-sm);
  background: var(--anth-surface-raised);
  color: var(--anth-ink-muted);
  font-size: var(--anth-text-small-size);
  font-variant-numeric: tabular-nums;
  cursor: pointer;
  transition: background-color var(--anth-duration-fast) var(--anth-ease), border-color var(--anth-duration-fast) var(--anth-ease);
}

.topic-star:hover { border-color: var(--anth-rule-hover-strong); color: var(--anth-ink); }
.topic-star.active { border-color: var(--anth-accent); background: var(--anth-accent-soft); color: var(--anth-accent-ink); }
.topic-star:focus-visible { outline: none; box-shadow: var(--anth-focus-ring); }

.image-uploader {
  display: grid;
  place-items: center;
  min-height: calc(var(--anth-space-8) * 4);
  padding: var(--anth-space-4);
  border: 1px dashed var(--anth-rule-strong);
  border-radius: var(--anth-radius-md);
  background: var(--anth-surface-sunken);
  color: var(--anth-ink-muted);
  font-size: var(--anth-text-small-size);
  text-align: center;
  cursor: pointer;
}

.image-uploader:hover { border-color: var(--anth-rule-hover-strong); }
.image-uploader:focus-visible { outline: none; box-shadow: var(--anth-focus-ring); }
.image-uploader p { margin: 0; }
.preview-container { position: relative; width: 100%; }

.preview-container img {
  display: block;
  max-width: 100%;
  max-height: 220px;
  margin: 0 auto;
  border: 1px solid var(--anth-rule);
  border-radius: var(--anth-radius-xs);
}

.remove-btn { position: absolute; top: var(--anth-space-2); right: var(--anth-space-2); }

.topic-hint { margin: 0; color: var(--anth-ink-soft); font-size: var(--anth-text-small-size); }

.topic-drop {
  display: grid;
  justify-items: center;
  gap: var(--anth-space-2);
  padding: var(--anth-space-5);
  border: 1px dashed var(--anth-rule-strong);
  border-radius: var(--anth-radius-md);
  background: var(--anth-surface-sunken);
  color: var(--anth-ink-muted);
  font-size: var(--anth-text-small-size);
  text-align: center;
}

.topic-drop p { margin: 0; }

.topic-spinner {
  width: var(--anth-space-4);
  height: var(--anth-space-4);
  border: 2px solid var(--anth-rule-strong);
  border-top-color: var(--anth-accent);
  border-radius: 50%;
  animation: topic-spin 0.9s linear infinite;
}

@keyframes topic-spin { to { transform: rotate(1turn); } }
@media (prefers-reduced-motion: reduce) {
  .topic-spinner { animation: none; }
  .topic-card { transition: none; }
}

@media (max-width: 900px) {
  .topic-manage-page.workspace { height: auto; }
  .topic-main .scroll-region { overflow: visible; }
}

@media (max-width: 600px) {
  .topic-form__row { grid-template-columns: minmax(0, 1fr); }
}

@media (max-width: 520px) {
  .topic-type-filter { flex-basis: 100%; display: flex; }
  .topic-type-filter .segmented-item { flex: 1 1 0; min-width: 0; padding: 0 var(--anth-space-2); }
  .topic-filter-select { flex: 1 1 8rem; }
  .topic-library-actions { margin-inline-start: 0; justify-content: flex-start; }
  .topic-card__main { flex-direction: column; }
  .topic-card.has-thumb .topic-thumb {
    flex: 0 0 auto;
    width: auto;
    height: 120px;
    margin: var(--anth-space-4) var(--anth-space-4) 0;
  }
}
</style>
