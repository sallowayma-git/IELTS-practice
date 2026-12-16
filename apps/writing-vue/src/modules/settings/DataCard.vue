<template>
  <section id="settings-data" data-tour="settings-data" class="card settings-card data-management-panel" aria-labelledby="settings-data-title">
    <div class="panel-header">
      <div class="settings-card__head">
        <h2 id="settings-data-title">{{ t('settings.data') }}</h2>
      </div>
    </div>
    <div id="settings-reading" class="setting-row" data-reading-settings>
      <div class="setting-row__copy">
        <strong>{{ t('settings.data-management') }}</strong>
        <span>{{ t('settings.data-management-help') }}</span>
      </div>
      <div class="setting-row__control">
        <button class="btn btn-secondary" type="button" aria-haspopup="dialog" :disabled="busy" @click="openDialog('manage')">{{ t('settings.manage') }}</button>
      </div>
    </div>

    <section class="transfer-section" aria-labelledby="transfer-title">
      <strong id="transfer-title">{{ t('settings.transfer') }}</strong>
      <div class="transfer-actions">
        <button v-for="mode in ['import', 'export']" :key="mode" type="button" :data-transfer="mode"
          aria-haspopup="dialog" :disabled="busy" @click="openDialog(mode)">
          <svg viewBox="0 0 24 24" width="21" height="21" fill="none" stroke="currentColor"
            stroke-width="1.65" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
            <path d="M3 16v4h18v-4" />
            <path :d="mode === 'import' ? 'M12 3v12m-5-5 5 5 5-5' : 'M12 15V3m-5 5 5-5 5 5'" />
          </svg>
          <span class="setting-row__copy">
            <strong>{{ t('settings.' + mode + '-data') }}</strong>
            <span>{{ t('settings.' + mode + '-hint') }}</span>
          </span>
        </button>
      </div>
    </section>

    <div id="settings-data-safety" class="setting-row" data-backup-status>
      <div class="setting-row__copy">
        <strong>{{ t('settings.restore-points') }}</strong>
        <span data-auto-save>{{ protectionLine }}</span>
      </div>
      <div class="setting-row__control">
        <button class="btn btn-secondary" type="button" data-save-point :disabled="busy || damaged || !backupStatus"
          :title="t('settings.manual-limit')" @click="savePoint">{{ saving ? t('settings.working') : t('settings.save-now') }}</button>
        <button class="btn btn-secondary" type="button" data-settings-open="time-machine" aria-haspopup="dialog"
          :disabled="busy" @click="openDialog('restore')">{{ t('settings.restore') }}</button>
      </div>
    </div>
    <div v-if="!dialog && transfer.message.value.text" :class="['inline-message', `inline-message-${transfer.message.value.type}`]" role="status">
      {{ transfer.message.value.text }}
    </div>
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
  </section>

  <TransferDialog v-if="dialog === 'import' || dialog === 'export'" :mode="dialog" :busy="transfer.busy.value"
    :message="transfer.message.value" :read-only="damaged" @close="closeTransfer"
    @export="transfer.exportData" @import="transfer.importFromFile" @changed="reloadBackupStatus" />
  <TimeMachineDialog v-if="dialog === 'restore'"
    :points="transfer.points.value" :loading="transfer.loadingPoints.value" :error="transfer.pointsError.value"
    :busy="busy" :message="transfer.message.value"
    @close="closeTransfer" @restore="transfer.restoreToPoint">
    <div class="settings-panel">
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
  </TimeMachineDialog>
  <LibraryDataDialog v-if="dialog === 'manage'" :read-only="damaged || busy"
    @changed="reloadBackupStatus" @close="dialog = ''" />
</template>

<script setup>
import { t } from '@/i18n/index.js'
import { computed, onMounted, ref } from 'vue'
import { useBackupStatus, isDamaged, formatSnapshotTime, CORRUPT_WARNING } from '@/composables/useBackupStatus.js'
import LibraryDataDialog from './LibraryDataDialog.vue'
import TransferDialog from './TransferDialog.vue'
import TimeMachineDialog from './TimeMachineDialog.vue'
import { formatPointTime, useDataTransfer } from './useDataTransfer.js'

const props = defineProps({
  appVersion: { type: String, default: '' }
})
const emit = defineEmits(['restored'])

const dialog = ref('')
const saving = ref(false)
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
  }
})

const damaged = computed(() => isDamaged(backupStatus.value))

const busy = computed(() => transfer.busy.value || mirrorBusy.value)
const protectionLine = computed(() => {
  if (backupStatusError.value) return '—'
  if (!backupStatus.value) return t('settings.checking')
  const point = backupStatus.value.latestAuto
  return point?.createdAt ? t('settings.last-auto', { time: formatPointTime(point) }) : t('settings.no-auto')
})

function openDialog(mode) {
  transfer.notify('info', '')
  dialog.value = mode
  if (mode === 'restore') transfer.refreshPoints()
}

function closeTransfer() {
  transfer.notify('info', '')
  dialog.value = ''
}

async function savePoint() {
  transfer.notify('info', '')
  saving.value = true
  try {
    await transfer.savePoint()
  } finally {
    saving.value = false
  }
}

onMounted(reloadBackupStatus)
</script>

<style scoped>
.mirror-disable { justify-self: start; }
.restore-steps { margin: 0; padding-left: 1.25rem; }
.transfer-section {
  padding-block: var(--anth-space-3);
  border-block: 1px solid var(--anth-rule);
  container-type: inline-size;
}
.transfer-section > strong { font-weight: var(--anth-weight-medium); }
.transfer-actions { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); margin-top: var(--anth-space-2); }
.transfer-actions button {
  display: flex;
  align-items: center;
  gap: var(--anth-space-3);
  padding: var(--anth-space-2) var(--anth-space-3);
  background: transparent;
  color: inherit;
  border: 0;
  border-radius: 0;
  font: inherit;
  text-align: start;
  cursor: pointer;
}
.transfer-actions button + button { border-inline-start: 1px solid var(--anth-rule); }
#settings-reading .setting-row__copy { flex-basis: 10rem; }
.transfer-actions button:hover { background: var(--anth-surface-raised); }
.transfer-actions button:disabled { opacity: .55; cursor: default; }
.transfer-actions svg { flex-shrink: 0; }
.transfer-actions .setting-row__copy { flex-basis: 0; }
@container (max-width: 420px) {
  .transfer-actions { grid-template-columns: 1fr; }
  .transfer-actions button + button { border-inline-start: none; }
}
</style>
