<template>
  <section class="settings-panel storage-panel" data-storage-usage aria-labelledby="storage-title">
    <div class="panel-header settings-panel__head">
      <div>
        <h3 id="storage-title">{{ t('storage.title') }}</h3>
        <p>{{ t('storage.help') }}</p>
      </div>
      <button class="btn btn-secondary btn-sm" type="button" :disabled="busy" @click="refresh">
        {{ busy ? t('settings.working') : t('storage.refresh') }}
      </button>
    </div>
    <p v-if="busy && !usage" role="status">{{ t('settings.loading') }}</p>
    <p v-if="error" class="inline-message inline-message-error" role="alert">{{ t('storage.error') }}</p>
    <p v-if="notice" class="inline-message inline-message-info" role="status">{{ notice }}</p>
    <template v-if="chart">
      <StorageBreakdown :chart="chart" v-slot="{ item }">
        <button class="btn btn-secondary btn-sm" type="button"
          :aria-label="item.key === 'database' ? t('storage.compact') : t('storage.cleanName', { name: t('storage.' + item.key) })"
          :disabled="readOnly || busy || !item.bytes || (item.key === 'database' && !usage.canCompact)"
          @click="ask(item.key)">{{ item.key === 'database' ? t('storage.compress') : t('storage.clean') }}</button>
      </StorageBreakdown>
      <div class="storage-details">
        <div v-if="usage.syncBackups" class="setting-row">
          <div class="setting-row__copy">
            <strong>{{ t('storage.syncBackups') }} · {{ formatBytes(usage.syncBackups.bytes) }}</strong>
            <span>{{ t('storage.syncBreakdown', usage.syncBackups) }}</span>
          </div>
        </div>
        <div class="setting-row">
          <div class="setting-row__copy">
            <strong>{{ t('storage.attempts') }} · {{ usage.attempts }}</strong>
            <span>{{ t('storage.free') }} · {{ formatBytes(usage.free) }}</span>
            <span>{{ usage.canCompact ? t('storage.ready') : t('storage.threshold') }}</span>
          </div>
        </div>
        <div class="setting-row">
          <div class="setting-row__copy">
            <strong>{{ t('storage.operational') }} · {{ formatBytes(usage.operational) }}</strong>
            <span>{{ t('storage.maintained') }} · {{ usage.maintained ? formatUiDate(usage.maintained, { dateStyle: 'medium', timeStyle: 'short' }) : '—' }}</span>
          </div>
          <button type="button" class="btn btn-secondary btn-sm" data-storage-key="operational"
            :disabled="readOnly || busy" @click="ask('operational')">{{ t('storage.cleanLogs') }}</button>
        </div>
      </div>
    </template>
  </section>
</template>

<script setup>
import { ref, toRefs } from 'vue'
import { t, formatUiDate } from '@/i18n/index.js'
import { compactStorage, cleanStorage } from '@/api/settings-repository.js'
import { useSettingsConfirm } from './useSettingsConfirm.js'
import { formatBytes } from './storageUsage.js'
import StorageBreakdown from './StorageBreakdown.vue'

const props = defineProps({ readOnly: Boolean, storage: { type: Object, required: true } })
const emit = defineEmits(['changed'])
const confirm = useSettingsConfirm()
const { usage, busy, error, chart } = toRefs(props.storage)
const notice = ref('')

function refresh() {
  notice.value = ''
  return props.storage.refresh()
}

function ask(key) {
  const compact = key === 'database'
  const name = t('storage.' + key)
  confirm({
    title: compact ? t('storage.compact') : t('storage.cleanName', { name }),
    message: compact ? t('storage.confirm') : t('storage.impact.' + key),
    danger: !compact && key !== 'wal',
    confirmLabel: compact ? t('storage.compact') : t('storage.clean'),
    onConfirm: async () => {
      if (props.readOnly) throw new Error(t('storage.error'))
      const before = usage.value[key]
      const done = compact ? await compactStorage() : await cleanStorage(key)
      emit('changed')
      await refresh()
      if (!usage.value) return
      const difference = before - usage.value[key]
      notice.value = done && difference > 0
        ? t('storage.reduced', { name, size: formatBytes(difference) })
        : t('storage.unchanged', { name })
    }
  })
}

</script>

<style scoped>
.storage-panel .settings-panel__head > div { flex: 1 1 10rem; }
.storage-details { border-top: 1px solid var(--anth-rule); }
</style>
