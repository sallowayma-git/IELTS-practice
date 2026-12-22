<template>
  <div class="my-questions">
    <header class="page-header">
      <div class="page-header-top">
        <h1>{{ t('authoring.my-questions') }}</h1>
        <div class="page-header-actions">
          <button class="btn btn-secondary" type="button" @click="importing = true">{{ t('authoring.import-pdf') }}</button>
          <button class="btn btn-secondary" type="button" :disabled="creating" @click="create('listening')">{{ t('authoring.new-listening') }}</button>
          <button class="btn btn-primary" type="button" :disabled="creating" @click="create('reading')">{{ t('authoring.new-reading') }}</button>
        </div>
      </div>
      <p class="page-header-desc">
        {{ t('authoring.writing-elsewhere') }}
        <RouterLink to="/topics">{{ t('authoring.writing-topics') }}</RouterLink>
      </p>
    </header>

    <div v-if="message" class="inline-message inline-message-error" role="alert">{{ message }}</div>
    <p v-if="loading" role="status">{{ t('authoring.loading') }}</p>

    <div v-else-if="!exams.length && !message" class="empty-state">
      <h3>{{ t('authoring.empty-title') }}</h3>
      <p class="empty-state-desc">{{ t('authoring.empty-help') }}</p>
    </div>

    <ul v-else-if="exams.length" class="list my-questions__list">
      <li v-for="exam in exams" :key="exam.id" class="list-row">
        <span class="list-row-lead">
          <span class="tag tag-neutral">{{ exam.activity === 'listening' ? t('authoring.listening') : t('authoring.reading') }}</span>
        </span>
        <span class="list-row-main">
          <span class="list-row-title">{{ titleOf(exam) }}</span>
          <span class="list-row-meta">
            <span>{{ t('authoring.question-count', { n: exam.questionCount }) }}</span>
            <span>{{ t(`authoring.state-${stateOf(exam)}`) }}</span>
            <span>{{ t('authoring.updated', { time: formatUiDate(exam.updatedAt, { dateStyle: 'medium', timeStyle: 'short' }) }) }}</span>
          </span>
        </span>
        <span class="list-row-trail">
          <span v-if="exam.publishedAudioMissing" class="section-meta">{{ t('authoring.published-audio-missing') }}</span>
          <RouterLink v-else-if="exam.latestAssetId" class="btn btn-secondary btn-sm"
            :to="{ name: exam.activity === 'listening' ? 'PracticeListening' : 'PracticeReading', params: { assetId: exam.latestAssetId } }">
            {{ t('authoring.practise') }}
          </RouterLink>
          <RouterLink class="btn btn-ghost btn-sm" :to="{ name: 'ExamEditor', params: { examId: exam.id } }">{{ t('authoring.edit') }}</RouterLink>
          <button class="btn btn-danger-ghost btn-sm" type="button" aria-haspopup="dialog" @click="askDelete(exam)">{{ t('authoring.delete') }}</button>
        </span>
      </li>
    </ul>

    <ImportDialog :open="importing" @close="importing = false" @imported="imported" />
    <ConfirmDialog v-if="confirm.open" :state="confirm" :ready="!confirm.busy" :close="closeConfirm" :execute="remove" />
  </div>
</template>

<script setup>
import { onMounted, reactive, ref } from 'vue'
import { useRouter } from 'vue-router'
import { authoringAction } from '@/api/authoring-repository.js'
import { formatUiDate, formatUiError, t } from '@/i18n/index.js'
import ConfirmDialog from '@/modules/settings/ConfirmDialog.vue'
import ImportDialog from './import/ImportDialog.vue'
import { newPaper } from './paper.js'

const router = useRouter()
const exams = ref([])
const loading = ref(true)
const creating = ref(false)
const importing = ref(false)
const message = ref('')
const confirm = reactive({ open: false, busy: false, danger: true, title: '', message: '', confirmLabel: '', error: '', keyword: '', id: '' })

const titleOf = (exam) => exam.title.trim() || t('authoring.untitled')

function stateOf(exam) {
  if (exam.publishedRevision == null) return 'draft'
  return exam.revision > exam.publishedRevision ? 'changed' : 'published'
}

async function load() {
  try {
    exams.value = (await authoringAction({ kind: 'list' })).exams
    message.value = ''
  } catch (error) {
    message.value = formatUiError(error)
  } finally {
    loading.value = false
  }
}

const edit = (examId) => router.push({ name: 'ExamEditor', params: { examId } })

async function create(activity) {
  creating.value = true
  try {
    const title = t(activity === 'reading' ? 'authoring.default-reading-title' : 'authoring.default-listening-title')
    await edit((await authoringAction({ kind: 'create', paper: newPaper(activity, title) })).id)
  } catch (error) {
    message.value = formatUiError(error)
  } finally {
    creating.value = false
  }
}

function imported(ids) {
  importing.value = false
  if (ids.length === 1) edit(ids[0])
  else load()
}

function askDelete(exam) {
  Object.assign(confirm, {
    open: true,
    busy: false,
    error: '',
    id: exam.id,
    title: t('authoring.delete-title', { title: titleOf(exam) }),
    message: t('authoring.delete-message'),
    confirmLabel: t('authoring.delete')
  })
}

function closeConfirm() {
  if (!confirm.busy) confirm.open = false
}

async function remove() {
  confirm.busy = true
  confirm.error = ''
  try {
    await authoringAction({ kind: 'delete', id: confirm.id })
    confirm.open = false
    await load()
  } catch (error) {
    confirm.error = formatUiError(error)
  } finally {
    confirm.busy = false
  }
}

onMounted(load)
</script>

<style scoped>
.my-questions { display: flex; flex-direction: column; gap: var(--anth-space-4); width: 100%; max-width: var(--anth-shell-max); margin: 0 auto; }
.my-questions > .page-header { margin-bottom: 0; }
.my-questions__list { margin: 0; padding: 0; list-style: none; }
</style>
