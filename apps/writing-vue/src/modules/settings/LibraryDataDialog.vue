<template>
  <div ref="root" class="settings-detail-modal library-data-modal" role="dialog" aria-modal="true" :aria-label="t('settings.question-banks-and-practice-records')" v-on="scrim">
    <section class="dialog dialog-lg settings-detail-panel library-data-dialog">
      <div class="settings-detail-chrome">
        <header class="settings-detail-head">
          <div class="settings-detail-head__copy">
            <h3>{{ t('settings.question-banks-and-practice-records') }}</h3>
            <p class="field-help">{{ t('settings.import-and-export-reading-and-writing-question') }}</p>
          </div>
          <button class="btn btn-icon settings-detail-close" type="button" :aria-label="t('settings.close-question-banks-and-practice-records')" @click="emit('close')">×</button>
        </header>
      </div>

      <div v-if="message.text" :class="['inline-message', `inline-message-${message.type}`]" role="status">{{ message.text }}</div>

      <section class="settings-panel" aria-labelledby="library-reading-title">
        <div class="panel-header settings-panel__head">
          <div>
            <h3 id="library-reading-title">{{ t('settings.reading-bank') }}</h3>
            <p>{{ t('settings.atlas-uses-a-local-rust-and-sqlite') }}</p>
          </div>
        </div>
        <div v-if="reading.message.value.text" :class="['inline-message', `inline-message-${reading.message.value.type}`]" role="status">
          {{ reading.message.value.text }}
        </div>
        <div class="setting-row">
          <div class="setting-row__copy">
            <strong>{{ t('settings.question-bank-status') }}</strong>
            <span>{{ reading.summary.value }}</span>
          </div>
          <div class="setting-row__control">
            <button class="btn btn-secondary" type="button" data-action="reload-reading-library" :disabled="reading.loading.value" @click="reading.reloadWithNotice">{{ t('settings.reload') }}</button>
          </div>
        </div>
        <div class="setting-row">
          <div class="setting-row__copy">
            <strong>{{ t('settings.reading-practice-records') }}</strong>
            <span>{{ t('settings.export-the-records-to-a-json-file') }}</span>
          </div>
          <div class="setting-row__control">
            <button class="btn btn-secondary" type="button" data-action="export-reading-archive" :disabled="reading.busy.value" @click="reading.exportArchive">{{ t('settings.export-records') }}</button>
            <button class="btn btn-secondary" type="button" data-action="import-reading-archive" :disabled="reading.busy.value" @click="archiveInput?.click()">{{ t('settings.import-records') }}</button>
            <input
              ref="archiveInput"
              hidden
              data-reading-archive-import-input
              type="file"
              accept="application/json,.json"
              @change="reading.importArchiveFromInput"
            />
          </div>
        </div>
        <ZyzReadingImport />
      </section>

      <section class="settings-panel" aria-labelledby="library-writing-title">
        <div class="panel-header settings-panel__head">
          <div>
            <h3 id="library-writing-title">{{ t('settings.writing-topic-bank') }}</h3>
            <p>{{ writingStatus }}</p>
          </div>
        </div>
        <div class="settings-stats">
          <div class="stat">
            <span class="stat-label">{{ t('settings.total-topics') }}</span>
            <span id="total-exams" class="stat-value">{{ writingStats.total }}</span>
          </div>
          <div class="stat">
            <span class="stat-label">Task 1</span>
            <span id="html-exams" class="stat-value">{{ writingStats.task1 }}</span>
          </div>
          <div class="stat">
            <span class="stat-label">Task 2</span>
            <span id="pdf-exams" class="stat-value">{{ writingStats.task2 }}</span>
          </div>
        </div>
        <p class="field-help">{{ t('settings.counted-at') }}<span id="last-update">{{ writingStats.countedAt }}</span></p>
        <div class="setting-row">
          <div class="setting-row__copy">
            <strong>{{ t('settings.open-the-writing-topic-bank') }}</strong>
            <span>{{ t('settings.browse-the-topic-bank-and-start-practicing') }}</span>
          </div>
          <div class="setting-row__control">
            <button class="btn btn-secondary" id="load-library-btn" type="button" @click="openWritingTopicLibrary">{{ t('settings.open-the-writing-topic-bank') }}</button>
          </div>
        </div>
      </section>

      <section class="settings-panel danger-zone" aria-labelledby="library-danger-title">
        <div class="panel-header settings-panel__head">
          <div>
            <h3 id="library-danger-title">{{ t('settings.destructive-actions') }}</h3>
            <p>{{ t('settings.clearing-history-is-permanent-use-export-data') }}</p>
          </div>
        </div>
        <div v-for="scope in clearRows" :key="scope.key" class="setting-row">
          <div class="setting-row__copy">
            <strong>{{ scope.title }}</strong>
            <span>{{ scope.hint }}</span>
          </div>
          <div class="setting-row__control">
            <button class="btn btn-danger" type="button" @click="confirmClearHistory(scope.key)">{{ scope.button }}</button>
          </div>
        </div>
      </section>
    </section>
  </div>
</template>

<script setup>
import { t } from '@/i18n/index.js'
import { onMounted, ref } from 'vue'
import { useRouter } from 'vue-router'
import { essays } from '@/api/client.js'
import ZyzReadingImport from '@/modules/practice-reading/components/ZyzReadingImport.vue'
import { useDialogFocus } from './useDialogFocus.js'
import { useScrimDismiss } from './useScrimDismiss.js'
import { useEscapeClose } from './useEscapeClose.js'
import { useSettingsConfirm } from './useSettingsConfirm.js'
import { useWritingLibraryStats } from './useWritingLibraryStats.js'

defineProps({
  /** The card's useReadingDataTools() instance, so row summary and dialog agree. */
  reading: { type: Object, required: true }
})
const emit = defineEmits(['close'])
const root = ref(null)
const scrim = useScrimDismiss(() => emit('close'))
useDialogFocus(root)
useEscapeClose(() => emit('close'))

const router = useRouter()
const confirm = useSettingsConfirm()
const { stats: writingStats, status: writingStatus, load: loadWritingStats } = useWritingLibraryStats()
const archiveInput = ref(null)
const message = ref({ type: 'info', text: '' })

// Scope of 清空历史: activity null clears both products.
const CLEAR_SCOPES = {
  reading: { label: t('settings.reading'), activity: 'reading', message: t('settings.this-permanently-deletes-all-finished-reading-records') },
  writing: { label: t('settings.writing'), activity: 'writing', message: t('settings.this-permanently-deletes-all-finished-writing-records') },
  all: { label: t('settings.all'), activity: null, message: t('settings.this-permanently-deletes-all-finished-reading-and') }
}

const clearRows = [
  { key: 'reading', title: t('settings.clear-reading-history'), hint: t('settings.permanently-delete-all-finished-reading-records'), button: t('settings.clear-reading-history-2') },
  { key: 'writing', title: t('settings.clear-writing-history'), hint: t('settings.permanently-delete-all-finished-writing-records'), button: t('settings.clear-writing-history-2') },
  { key: 'all', title: t('settings.clear-all-history'), hint: t('settings.permanently-delete-all-finished-reading-and-writing'), button: t('settings.clear-all-history-2') }
]

function confirmClearHistory(scope) {
  const { label, activity, message: warning } = CLEAR_SCOPES[scope]
  confirm({
    title: t('settings.clear-history', { p0: (label) }),
    message: warning,
    keyword: t('settings.confirm-deletion'),
    confirmLabel: t('settings.confirm-clearing', { p0: (label) }),
    onConfirm: async () => {
      await essays.deleteAll(activity)
      message.value = { type: 'success', text: t('settings.cleared-history', { p0: (label) }) }
    }
  })
}

function openWritingTopicLibrary() {
  emit('close')
  router.push({ name: 'TopicManage' })
}

onMounted(loadWritingStats)
</script>
