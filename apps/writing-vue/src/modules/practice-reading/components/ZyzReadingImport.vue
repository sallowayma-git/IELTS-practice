<template>
  <div class="setting-row" data-zyz-reading-import>
    <div class="setting-row-main">
      <div>
        <strong>{{ t('reading.import-zyz-reading-records') }}</strong>
        <p class="settings-help">{{ t('reading.export-json-from-the-zyz-practice') }}</p>
      </div>
      <button class="btn btn-secondary" type="button" :disabled="busy" data-zyz-preview @click="input?.click()">
        {{ t('reading.select-json') }}
      </button>
      <input ref="input" type="file" accept=".json,application/json" hidden @change="selectFile" />
    </div>
    <p v-if="error" class="inline-message inline-message-error" role="alert">{{ error }}</p>
    <p v-if="result" class="inline-message inline-message-success" data-zyz-result role="status">
      {{ t('reading.new') }} {{ result.imported }} {{ t('reading.records-duplicate') }} {{ result.duplicate }} {{ t('reading.records-conflicting') }} {{ result.conflict }} {{ t('reading.records-skipped') }} {{ result.skipped }} {{ t('reading.records') }}
    </p>
    <template v-if="preview">
      <p role="status" data-zyz-preview-counts>
        {{ filename }} {{ t('reading.ready') }} {{ preview.counts.ready }} {{ t('reading.duplicate') }} {{ preview.counts.duplicate }}
        {{ t('reading.conflict') }} {{ preview.counts.conflict }} {{ t('reading.skipped') }} {{ preview.counts.skipped }}
      </p>
      <details v-if="preview.rows.length">
        <summary>{{ t('reading.view-records') }}</summary>
        <ul class="zyz-reading-import__records">
          <li v-for="row in preview.rows.slice(0, visible)" :key="JSON.stringify([row.parentRecordId, row.partIndex, row.recordId])">
            <span><template v-if="row.partIndex">{{ t('reading.passage-2') }} {{ row.partIndex }} {{ t('reading.in-set') }} </template>{{ row.title || row.examId || row.recordId }}</span>
            <span>{{ rowLabel(row) }}</span>
          </li>
        </ul>
        <button v-if="preview.rows.length > visible" type="button" class="btn-text" @click="visible += 40">
          {{ t('reading.show-more') }}
        </button>
      </details>
      <div class="zyz-reading-import__actions">
        <button class="btn btn-primary" type="button" :disabled="readOnly || busy || !preview.counts.ready"
          data-zyz-confirm @click="confirm">{{ t('reading.import') }} {{ preview.counts.ready }} {{ t('reading.records-2') }}</button>
        <button class="btn btn-secondary" type="button" :disabled="busy" @click="clear">{{ t('reading.cancel') }}</button>
      </div>
    </template>
  </div>
</template>

<script setup>
import { t } from '../../../i18n/index.js'
import { ref, shallowRef } from 'vue'
import { commitZyzReadingImport, previewZyzReadingImport } from '@/api/zyz-reading-import.js'

const props = defineProps({ readOnly: Boolean })
const emit = defineEmits(['changed', 'busy'])
const labels = {
  get ready() { return t('reading.ready-to-import') },
  get duplicate() { return t('reading.imported') },
  get conflict() { return t('reading.this-record-differs-the-existing-copy') },
  get otherActivity() { return t('reading.other-subject') },
  get unsupportedRecord() { return t('reading.this-record-has-no-reading-answers') },
  get incompleteSuiteChild() { return t('reading.skipped-a-passage-in-the-set') },
  get unknownAsset() { return t('reading.no-matching-passage-was-found-in') },
  get questionMismatch() { return t('reading.skipped-the-question-numbers-or-answer') }
}
const input = ref(null)
const filename = ref('')
const preview = shallowRef(null)
const result = shallowRef(null)
const error = ref('')
const visible = ref(40)
const busy = ref(false)
let payloadText = ''

function rowLabel(row) {
  if (row.status === 'ready' && !row.scoreAvailable) return t('reading.answers-are-ready-to-import-with')
  if (row.status === 'ready' && row.unknownQuestionGrades) return t('reading.ready-to-import-some-answers-were')
  return labels[row.status] || t('reading.skip')
}

function clear() {
  preview.value = null
  result.value = null
  error.value = ''
  filename.value = ''
  payloadText = ''
}

async function selectFile(event) {
  const selected = event.target.files?.[0]
  event.target.value = ''
  if (!selected || busy.value) return
  clear()
  busy.value = true
  filename.value = selected.name
  visible.value = 40
  try {
    if (selected.size > 64 * 1024 * 1024) throw new Error(t('reading.this-file-is-larger-than-64'))
    payloadText = await selected.text()
    preview.value = await previewZyzReadingImport(payloadText)
  } catch (failure) {
    error.value = failure?.message || t('reading.could-not-read-the-zyz-backup')
    payloadText = ''
  } finally {
    busy.value = false
  }
}

async function confirm() {
  if (props.readOnly || busy.value || !preview.value?.counts.ready) return
  busy.value = true
  error.value = ''
  emit('busy', true)
  try {
    result.value = await commitZyzReadingImport(payloadText, preview.value.planId)
    preview.value = null
    payloadText = ''
    emit('changed')
  } catch (failure) {
    error.value = failure?.message || t('reading.could-not-import-the-zyz-backup')
  } finally {
    busy.value = false
    emit('busy', false)
  }
}
</script>

<style scoped>
[data-zyz-reading-import] { display: grid; gap: var(--anth-space-3); }
.setting-row-main, .zyz-reading-import__actions {
  display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: var(--anth-space-2);
}
.zyz-reading-import__actions { justify-content: flex-start; }
.zyz-reading-import__records { margin: var(--anth-space-2) 0; padding: 0; list-style: none; }
.zyz-reading-import__records li {
  display: flex; flex-wrap: wrap; justify-content: space-between; gap: var(--anth-space-2);
  padding-block: var(--anth-space-2); overflow-wrap: anywhere;
}
</style>
