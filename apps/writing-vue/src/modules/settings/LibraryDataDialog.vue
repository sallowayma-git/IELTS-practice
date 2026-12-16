<template>
  <div ref="root" class="settings-detail-modal library-data-modal" role="dialog" aria-modal="true" :aria-label="t('settings.data-management')" v-on="scrim">
    <section ref="panel" class="dialog dialog-lg settings-detail-panel library-data-dialog">
      <div class="settings-detail-chrome">
        <header class="settings-detail-head">
          <div class="settings-detail-head__copy">
            <h3>{{ t('settings.data-management') }}</h3>
          </div>
          <button class="btn btn-icon settings-detail-close" type="button" :aria-label="t('settings.close-data-management')" @click="emit('close')">×</button>
        </header>
        <nav class="tabs settings-tabs" :aria-label="t('settings.data-management')">
          <button v-for="(label, key) in sections" :key="key" type="button" :data-section="key"
            :class="['tab settings-tab', { active: section === key }]" :aria-pressed="section === key" :aria-label="t(label)" @click="selectSection(key)">
            <span class="data-tab-full">{{ t(label) }}</span>
            <span class="data-tab-short">{{ t('settings.short.' + key) }}</span>
            <span v-if="key !== 'storage'" class="data-value">{{ counts[key] }}</span>
          </button>
        </nav>
      </div>
      <StoragePanel v-if="section === 'storage'" :storage="storage" :read-only="locked" @changed="emit('changed')" />

      <section v-show="section === 'reading'" class="settings-panel" aria-labelledby="library-reading-title">
        <div class="panel-header settings-panel__head">
          <div>
            <h3 id="library-reading-title">{{ t('settings.reading-bank') }}</h3>
            <p>{{ t('settings.bank-help') }}</p>
          </div>
        </div>
        <div v-if="reading.counts.value" class="settings-stats">
          <button v-for="(count, part) in reading.counts.value.parts" :key="part" type="button" class="stat data-stat"
            :data-part="part" :aria-label="t('settings.browse-count', { name: part, n: count })" @click="openReadingBank(part)">
            <span class="stat-label">{{ part }}</span>
            <span class="stat-value">{{ formatUiNumber(count) }}</span>
          </button>
        </div>
        <div v-if="reading.message.value.text" :class="['inline-message', `inline-message-${reading.message.value.type}`]" role="status">
          {{ reading.message.value.text }}
        </div>
        <div class="setting-row">
          <div class="setting-row__copy">
            <strong>{{ t('settings.question-bank-status') }}</strong>
            <span>{{ reading.summary.value }}</span>
            <span>{{ t('settings.atlas-uses-a-local-rust-and-sqlite') }}</span>
          </div>
          <div class="setting-row__control">
            <button class="btn btn-secondary" type="button" @click="openReadingBank('all')">{{ t('settings.browse-reading') }}</button>
            <button class="btn btn-secondary" type="button" data-action="reload-reading-library" :disabled="reading.loading.value" @click="reading.reloadWithNotice">{{ t('settings.reload') }}</button>
          </div>
        </div>
        <ZyzReadingImport :read-only="readOnly || reading.busy.value" @busy="importing = $event" @changed="changed" />
      </section>

      <section v-show="section === 'writing'" class="settings-panel" aria-labelledby="library-writing-title">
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
          <button v-for="index in [1, 2]" :key="index" type="button" class="stat data-stat" :data-task="index"
            :aria-label="t('settings.browse-count', { name: 'Task ' + index, n: writingStats['task' + index] })"
            @click="openWritingTopicLibrary('task' + index)">
            <span class="stat-label">Task {{ index }}</span>
            <span :id="index === 1 ? 'html-exams' : 'pdf-exams'" class="stat-value">{{ writingStats['task' + index] }}</span>
          </button>
        </div>
        <p class="field-help">{{ t('settings.counted-at') }}<span id="last-update">{{ writingStats.countedAt }}</span></p>
        <div class="setting-row">
          <div class="setting-row__copy">
            <strong>{{ t('settings.open-the-writing-topic-bank') }}</strong>
            <span>{{ t('settings.manage-writing-help') }}</span>
          </div>
          <div class="setting-row__control">
            <button class="btn btn-secondary" id="load-library-btn" type="button" @click="openWritingTopicLibrary()">{{ t('settings.open-the-writing-topic-bank') }}</button>
          </div>
        </div>
      </section>

      <section v-show="section === 'history'" class="settings-panel danger-zone" aria-labelledby="library-danger-title">
        <div class="panel-header settings-panel__head">
          <div>
            <h3 id="library-danger-title">{{ t('settings.practice-history') }}</h3>
            <p>{{ t('settings.history-help') }}</p>
          </div>
          <button class="btn btn-secondary btn-sm" type="button" :disabled="storage.busy" @click="storage.refresh">{{ t('storage.refresh') }}</button>
        </div>
        <p v-if="storage.error" class="inline-message inline-message-error" role="alert">{{ t('storage.error') }}</p>
        <div v-if="message" class="inline-message inline-message-success" role="status">{{ message }}</div>
        <div v-for="scope in clearRows" :key="scope.key" class="setting-row history-layer" :data-history="scope.key">
          <div class="setting-row__copy">
            <strong>{{ scope.label }} · {{ scope.display }}</strong>
            <span>{{ scope.hint }}</span>
          </div>
          <div class="setting-row__control">
            <button v-if="scope.key !== 'vocabulary'" class="btn btn-secondary btn-sm" type="button"
              :aria-label="t('settings.view-scope', { name: scope.label })" @click="openHistory(scope.key)">{{ t('settings.view-records') }}</button>
            <button class="btn btn-danger-ghost btn-sm" type="button" :aria-label="scope.title" :disabled="locked || storage.busy || !scope.count" @click="confirmClearHistory(scope.key)">{{ t('storage.clean') }}</button>
          </div>
        </div>
      </section>
    </section>
  </div>
</template>

<script setup>
import { t, formatUiNumber } from '@/i18n/index.js'
import { computed, nextTick, onMounted, ref } from 'vue'
import { useRouter } from 'vue-router'
import { useReadingDataTools } from '@/modules/practice-reading/useReadingDataTools.js'
import { essays } from '@/api/client.js'
import { useDeviceSyncRefresh } from '@/composables/useDeviceSyncRefresh.js'
import StoragePanel from './StoragePanel.vue'
import { useStorageUsage } from './useStorageUsage.js'
import ZyzReadingImport from '@/modules/practice-reading/components/ZyzReadingImport.vue'
import { useDialogFocus } from './useDialogFocus.js'
import { useScrimDismiss } from './useScrimDismiss.js'
import { useEscapeClose } from './useEscapeClose.js'
import { useSettingsConfirm } from './useSettingsConfirm.js'
import { useWritingLibraryStats } from './useWritingLibraryStats.js'

const props = defineProps({ readOnly: Boolean })
const reading = useReadingDataTools()
const emit = defineEmits(['close', 'changed'])
const section = ref('storage')
const panel = ref(null)
const storage = useStorageUsage()
const importing = ref(false)
const locked = computed(() => props.readOnly || importing.value || reading.busy.value)
const sections = {
  storage: 'storage.title',
  reading: 'settings.reading-bank',
  writing: 'settings.writing-topic-bank',
  history: 'settings.practice-history'
}
const root = ref(null)
const scrim = useScrimDismiss(() => emit('close'))
useDialogFocus(root)
useEscapeClose(() => emit('close'))

const router = useRouter()
const confirm = useSettingsConfirm()
const { stats: writingStats, status: writingStatus, load: loadWritingStats } = useWritingLibraryStats()
const message = ref('')

const refreshing = ref(false)
const history = computed(() => storage.usage?.history)
const formattedCount = value => Number.isFinite(value) ? formatUiNumber(value) : '—'
const counts = computed(() => ({
  reading: formattedCount(reading.counts.value?.total),
  writing: writingStats.value.total,
  history: formattedCount(history.value?.all)
}))

async function selectSection(key) {
  section.value = key
  await nextTick()
  panel.value?.scrollTo(0, 0)
  panel.value?.querySelector('[data-section="' + key + '"]')?.focus({ preventScroll: true })
}

const CLEAR_SCOPES = ['reading', 'writing', 'listening', 'vocabulary', 'all']
const clearRows = computed(() => CLEAR_SCOPES.map(key => {
  const label = t('settings.' + key)
  const count = history.value?.[key]
  return {
    key, label, count, version: storage.usage?.historyVersions?.[key],
    display: t('settings.clearable', { n: formattedCount(count) }),
    title: t('settings.clear-history', { p0: label }),
    hint: t('settings.clear-scope.' + key),
    button: t('settings.confirm-clearing', { p0: label })
  }
}))

function confirmClearHistory(scope) {
  const row = clearRows.value.find(item => item.key === scope)
  if (!row?.count || locked.value || storage.busy) return
  confirm({
    title: row.title,
    message: row.display + '\n' + row.hint + '\n' + t('settings.history-impact'),
    keyword: t('settings.confirm-deletion'),
    confirmLabel: row.button,
    onConfirm: async () => {
      if (locked.value) throw new Error(t('storage.error'))
      try {
        const { deleted } = await essays.deleteAll(scope === 'all' ? null : scope, row.count, row.version)
        message.value = t('settings.history-result', { n: deleted })
        await changed()
      } catch (error) {
        if (error?.code !== 'history.scope_changed') throw error
        await storage.refresh()
        throw new Error(t('settings.history-changed'))
      }
    }
  })
}

function openPage(name, query) {
  emit('close')
  router.push({ name, query })
}
function openReadingBank(part) {
  openPage('PracticeLibrary', { view: 'browse', part })
}
function openWritingTopicLibrary(type) {
  openPage('TopicManage', type ? { type } : {})
}
function openHistory(activity) {
  openPage('History', activity === 'all' ? {} : { activity })
}
async function changed() {
  emit('changed')
  await storage.refresh()
}

async function refreshAll() {
  refreshing.value = true
  try {
    await Promise.all([storage.refresh(), reading.reload(), loadWritingStats()])
  } finally {
    refreshing.value = false
  }
}
useDeviceSyncRefresh(() => Promise.all([storage.refresh(), loadWritingStats()]), {
  busy: () => locked.value || storage.busy || refreshing.value || !!document.querySelector('.settings-page > .dialog-overlay')
})
onMounted(refreshAll)
</script>
