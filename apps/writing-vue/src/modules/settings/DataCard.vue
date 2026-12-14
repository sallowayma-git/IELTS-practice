<template>
  <section id="settings-data" data-tour="settings-data" class="card settings-card data-management-panel" aria-labelledby="settings-data-title">
    <div class="panel-header">
      <div class="settings-card__head">
        <h2 id="settings-data-title">{{ t('settings.data') }}</h2>
        <p class="field-help">{{ t('settings.export-and-import-data-restore-a-point') }}</p>
      </div>
    </div>

    <div v-if="transfer.message.value.text" :class="['inline-message', `inline-message-${transfer.message.value.type}`]" role="status">
      {{ transfer.message.value.text }}
    </div>

    <div class="setting-row">
      <div class="setting-row__copy">
        <strong>{{ t('settings.export-data') }}</strong>
        <span>{{ t('settings.export-all-practices-essays-and-coaching-records') }}</span>
        <span v-if="transfer.lastExportPath.value" class="settings-path" :title="transfer.lastExportPath.value">{{ transfer.lastExportPath.value }}</span>
      </div>
      <div class="setting-row__control">
        <button class="btn btn-secondary" id="create-backup-btn" type="button" :disabled="transfer.busy.value" @click="transfer.exportData">
          {{ transfer.busy.value ? t('settings.working') : t('settings.export') }}
        </button>
      </div>
    </div>

    <div class="setting-row">
      <div class="setting-row__copy">
        <strong>{{ t('settings.import-data') }}</strong>
        <span>{{ t('settings.restore-an-export-to-replace-all-current') }}</span>
      </div>
      <div class="setting-row__control">
        <button class="btn btn-secondary" id="restore-backup-btn" type="button" :disabled="transfer.busy.value" @click="transfer.importFromFile">{{ t('settings.choose-a-file') }}</button>
      </div>
    </div>

    <div class="setting-row">
      <div class="setting-row__copy">
        <strong>{{ t('settings.restore-points') }}</strong>
        <span>{{ t('settings.restore-your-data-to-a-previous-point') }}</span>
      </div>
      <div class="setting-row__control">
        <button class="btn btn-secondary" type="button" data-settings-open="time-machine" @click="timeMachineOpen = true">{{ t('updates.view') }}</button>
      </div>
    </div>

    <div id="settings-data-safety" class="data-safety" data-backup-status>
      <div v-if="damaged" class="inline-message inline-message-error" role="alert">
        <strong>{{ CORRUPT_WARNING }}</strong>
        <span class="settings-path" :title="backupStatus.backupsDir">{{ t('settings.snapshot-folder-4') }}{{ backupStatus.backupsDir }}</span>
        <span v-if="backupStatus.integrityDetail">{{ backupStatus.integrityDetail }}</span>
        <span>{{ t('settings.the-app-cannot-restore-a-damaged-database') }}</span>
        <ol class="restore-steps">
          <li>{{ t('settings.close-the-app') }}</li>
          <li>{{ t('settings.open-the-snapshot-folder-above-2') }}</li>
          <li>{{ t('settings.choose-the-most-recent-pre-daily-db') }}</li>
          <li>{{ t('settings.replace-the-app-database-file') }}</li>
          <li>{{ t('settings.delete-the-wal-and-shm-files-from') }}</li>
          <li>{{ t('settings.reopen-the-app') }}</li>
        </ol>
      </div>
      <div v-if="backupStatusError" class="inline-message inline-message-error" role="alert">{{ backupStatusError }}</div>
      <div class="setting-row">
        <div class="setting-row__copy">
          <strong>{{ t('settings.automatic-protection') }}</strong>
          <span>{{ protectionLine }}</span>
        </div>
      </div>
      <div class="setting-row">
        <div class="setting-row__copy">
          <strong>{{ t('settings.mirror-folder-3') }}</strong>
          <span v-if="backupStatus?.mirrorDir" class="settings-path" :title="backupStatus.mirrorDir">{{ backupStatus.mirrorDir }}</span>
          <span v-else>{{ t('settings.optionally-save-a-second-copy-of-automatic') }}</span>
          <span v-if="backupStatus?.mirrorDir">{{ t('settings.latest-mirrored-snapshot-2') }}{{ formatSnapshotTime(backupStatus.mirrorLatest) }}</span>
          <span v-if="backupStatus?.mirrorReachable === false" class="inline-message inline-message-error" role="alert">{{ t('settings.the-mirror-folder-is-currently-unavailable-local-2') }}</span>
          <span v-if="mirrorError" class="inline-message inline-message-error" role="alert">{{ mirrorError }}</span>
          <button v-if="backupStatus?.mirrorDir" class="btn btn-link btn-sm mirror-disable" type="button" :disabled="mirrorBusy || backupStatus.readOnly" @click="disableMirror">{{ t('settings.disable') }}</button>
        </div>
        <div v-if="backupStatus" class="setting-row__control">
          <button class="btn btn-secondary" type="button" :disabled="mirrorBusy || backupStatus.readOnly" @click="pickMirror">{{ t('settings.choose-folder') }}</button>
        </div>
      </div>
    </div>

    <div class="setting-row" data-storage-usage>
      <div class="setting-row__copy" aria-live="polite">
        <strong>{{ t('storage.title') }}</strong>
        <span v-if="!usage">{{ t('storage.help') }}</span>
        <template v-else>
          <span>{{ t('storage.attempts') }} {{ usage.attempts }}</span>
          <span v-for="key in storageKeys" :key="key">{{ t('storage.' + key) }} {{ formatBytes(usage[key]) }}</span>
          <span>{{ t('storage.maintained') }} {{ usage.maintained ? new Date(usage.maintained).toLocaleString() : '—' }}</span>
          <button v-if="usage.canCompact && !backupStatus?.readOnly" class="btn btn-link btn-sm" type="button"
            :disabled="storageBusy || transfer.busy.value" @click="refreshStorage(true)">{{ t('storage.compact') }}</button>
        </template>
        <span v-if="storageError" class="inline-message inline-message-error">{{ t('storage.error') }}</span>
      </div>
      <div class="setting-row__control">
        <button type="button" class="btn btn-secondary" :disabled="storageBusy || damaged" @click="refreshStorage(false)">
          {{ storageBusy ? t('settings.working') : t('storage.refresh') }}
        </button>
      </div>
    </div>

    <div id="settings-reading" class="setting-row" data-reading-settings>
      <div class="setting-row__copy">
        <strong>{{ t('settings.question-banks-and-practice-records') }}</strong>
        <span>{{ readingData.summary.value }}</span>
        <span>{{ writingSummary }}</span>
      </div>
      <div class="setting-row__control">
        <button class="btn btn-secondary" type="button" @click="libraryOpen = true">{{ t('settings.manage') }}</button>
      </div>
    </div>
  </section>

  <TimeMachineDialog
    v-if="timeMachineOpen"
    :points="transfer.points.value"
    :error="transfer.pointsError.value"
    :busy="transfer.busy.value"
    :message="transfer.message.value"
    @close="timeMachineOpen = false"
    @restore="transfer.restoreToPoint"
  />
  <LibraryDataDialog v-if="libraryOpen" :reading="readingData" @close="libraryOpen = false" />
</template>

<script setup>
import { t } from '@/i18n/index.js'
import { computed, onMounted, ref } from 'vue'
import { useBackupStatus, isDamaged, formatSnapshotTime, CORRUPT_WARNING } from '@/composables/useBackupStatus.js'
import { useReadingDataTools } from '@/modules/practice-reading/useReadingDataTools.js'
import LibraryDataDialog from './LibraryDataDialog.vue'
import TimeMachineDialog from './TimeMachineDialog.vue'
import { useDataTransfer } from './useDataTransfer.js'
import { useWritingLibraryStats } from './useWritingLibraryStats.js'

const props = defineProps({
  appVersion: { type: String, default: '' }
})
const emit = defineEmits(['restored'])

import { getStorageUsage, compactStorage } from '@/api/settings-repository.js'

const usage = ref(null)
const storageBusy = ref(false)
const storageError = ref(false)
const storageKeys = ['database', 'wal', 'attachments', 'snapshots', 'operational', 'free']
function formatBytes(bytes) {
  return bytes < 1024 * 1024 ? (bytes / 1024).toFixed(1) + ' KiB' : (bytes / 1048576).toFixed(2) + ' MiB'
}
async function refreshStorage(compact) {
  if (storageBusy.value || (compact && !window.confirm(t('storage.confirm')))) return
  storageBusy.value = true
  storageError.value = false
  try {
    if (compact) await compactStorage()
    usage.value = await getStorageUsage()
  } catch {
    storageError.value = true
  } finally {
    storageBusy.value = false
  }
}

const timeMachineOpen = ref(false)
const libraryOpen = ref(false)
const readingData = useReadingDataTools()
const { summary: writingSummary, load: loadWritingStats } = useWritingLibraryStats()
const {
  status: backupStatus,
  loadError: backupStatusError,
  mirrorError,
  mirrorBusy,
  reload: reloadBackupStatus,
  pickMirror,
  disableMirror
} = useBackupStatus()
const transfer = useDataTransfer({
  appVersion: () => props.appVersion,
  onRestored: () => {
    emit('restored')
    reloadBackupStatus()
    readingData.reload()
    loadWritingStats()
  }
})

const damaged = computed(() => isDamaged(backupStatus.value))

// "数据库完整 · 最近自动保存点 …"
const protectionLine = computed(() => {
  const status = backupStatus.value
  if (!status) return t('settings.checking')
  const integrity = status.integrity === 'ok' ? t('settings.database-healthy') : t('settings.database-damaged')
  return t('settings.latest-automatic-snapshot-2', { p0: (integrity), p1: (formatSnapshotTime(status.latestAuto)) })
})

onMounted(() => {
  transfer.refreshPoints()
  reloadBackupStatus()
  readingData.reload()
  loadWritingStats()
})
</script>

<style scoped>
.mirror-disable { justify-self: start; }
.restore-steps { margin: 0; padding-left: 1.25rem; }
</style>
