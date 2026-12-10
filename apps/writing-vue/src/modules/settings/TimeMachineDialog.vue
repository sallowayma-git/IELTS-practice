<template>
  <div class="settings-detail-modal time-machine-modal" role="dialog" aria-modal="true" :aria-label="t('settings.restore-points')" @click.self="emit('close')">
    <section class="dialog dialog-lg settings-detail-panel time-machine-dialog">
      <div class="settings-detail-chrome">
        <header class="settings-detail-head">
          <div class="settings-detail-head__copy">
            <h3>{{ t('settings.restore-points') }}</h3>
            <p class="field-help">{{ t('settings.restore-your-data-to-an-earlier-point') }}</p>
          </div>
          <button class="btn btn-icon settings-detail-close" type="button" :aria-label="t('settings.close-time-machine')" @click="emit('close')">×</button>
        </header>
      </div>

      <section class="settings-panel" data-writing-settings-backup-list aria-labelledby="time-machine-points-title">
        <div class="panel-header settings-panel__head">
          <div>
            <h3 id="time-machine-points-title">{{ t('settings.restore-points-2') }}</h3>
            <p>{{ t('settings.these-include-manual-exports-and-snapshots-saved') }}</p>
          </div>
        </div>
        <div v-if="error" class="inline-message inline-message-error" role="alert">{{ error }}</div>
        <div v-else-if="!points.length" class="settings-empty">{{ t('settings.no-restore-points-yet-select-export-to') }}</div>
        <div v-else class="list settings-list">
          <div v-for="point in points" :key="point.grantId" class="list-row settings-list__row">
            <div class="list-row-main">
              <time class="time-machine__time" :datetime="point.createdAt || point.modifiedAt || undefined">{{ formatPointTime(point) }}</time>
              <div class="list-row-meta">
                <span>{{ pointSource(point) }}</span>
                <span>{{ formatBytes(point.sizeBytes) }}</span>
              </div>
            </div>
            <div class="list-row-trail">
              <button class="btn btn-ghost btn-sm" type="button" :disabled="busy" :aria-label="t('settings.restore-to') + ' ' + formatPointTime(point)" @click="emit('restore', point)">{{ t('settings.restore-to-this-point') }}</button>
            </div>
          </div>
        </div>
      </section>

      <section class="settings-panel" data-time-machine-auto aria-labelledby="time-machine-auto-title">
        <div class="panel-header settings-panel__head">
          <div>
            <h3 id="time-machine-auto-title">{{ t('settings.automatic-snapshots-2') }}</h3>
            <p>{{ t('settings.atlas-creates-daily-and-weekly-database-snapshots') }}</p>
          </div>
        </div>
        <div class="setting-row">
          <div class="setting-row__copy">
            <strong>{{ t('settings.latest-daily-snapshot-3') }}</strong>
            <span>{{ formatSnapshotTime(status?.latestDaily) }}</span>
          </div>
        </div>
        <div class="setting-row">
          <div class="setting-row__copy">
            <strong>{{ t('settings.latest-weekly-snapshot-3') }}</strong>
            <span>{{ formatSnapshotTime(status?.latestWeekly) }}</span>
          </div>
        </div>
        <div v-if="status?.backupsDir" class="setting-row">
          <div class="setting-row__copy">
            <strong>{{ t('settings.snapshot-folder-3') }}</strong>
            <span class="settings-path" :title="status.backupsDir">{{ status.backupsDir }}</span>
          </div>
        </div>
        <p class="settings-panel__hint">{{ t('settings.to-restore-manually-close-atlas-and-open-2') }}</p>
      </section>
    </section>
  </div>
</template>

<script setup>
import { t } from '@/i18n/index.js'
import { formatSnapshotTime } from '@/composables/useBackupStatus.js'
import { useEscapeClose } from './useEscapeClose.js'
import { formatBytes } from './format.js'
import { formatPointTime, pointSource } from './useDataTransfer.js'

defineProps({
  points: { type: Array, required: true },
  error: { type: String, default: '' },
  busy: { type: Boolean, default: false },
  /** backup_status_get payload; read-only here. */
  status: { type: Object, default: null }
})
const emit = defineEmits(['close', 'restore'])
useEscapeClose(() => emit('close'))
</script>

<style scoped>
.time-machine__time { font-weight: var(--anth-weight-medium); font-variant-numeric: tabular-nums; }
</style>
