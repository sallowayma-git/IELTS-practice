<template>
  <div ref="root" class="settings-detail-modal" role="dialog" aria-modal="true" aria-labelledby="transfer-heading" v-on="scrim">
    <section class="dialog settings-detail-panel transfer-dialog">
      <div class="settings-detail-chrome">
        <header class="settings-detail-head">
          <h3 id="transfer-heading">{{ t(importing ? 'settings.import-data' : 'settings.export-data') }}</h3>
          <button class="btn btn-icon settings-detail-close" type="button" :disabled="locked"
            :aria-label="t('settings.transfer-close')" @click="close">×</button>
        </header>
      </div>
      <div class="settings-panel">
        <div class="setting-row">
          <div class="setting-row__copy">
            <strong>{{ t('settings.transfer-all') }}</strong>
            <span>{{ t(importing ? 'settings.restore-an-export-to-replace-all-current' : 'settings.export-all-practices-essays-and-coaching-records') }}</span>
          </div>
          <button class="btn btn-secondary" type="button" :id="importing ? 'restore-backup-btn' : 'create-backup-btn'"
            :disabled="locked || (importing && readOnly)" @click="fullTransfer">
            {{ t(importing ? 'settings.choose-a-file' : 'settings.export') }}
          </button>
        </div>
        <div class="setting-row">
          <div class="setting-row__copy">
            <strong>{{ t('settings.transfer-reading') }}</strong>
            <span>{{ t(importing ? 'settings.archive-in' : 'settings.archive-out') }}</span>
          </div>
          <button class="btn btn-secondary" type="button" :data-action="mode + '-reading-archive'"
            :disabled="locked || (importing && readOnly)" @click="archiveTransfer">
            {{ t(importing ? 'settings.import-records' : 'settings.export-records') }}
          </button>
          <input v-if="importing" ref="archiveInput" hidden data-reading-archive-import-input type="file"
            accept="application/json,.json" @change="importArchive" />
        </div>
        <p v-if="notice.text" :class="['inline-message', 'inline-message-' + notice.type]" role="status">{{ notice.text }}</p>
      </div>
    </section>
  </div>
</template>

<script setup>
import { computed, ref } from 'vue'
import { t } from '@/i18n/index.js'
import { useReadingDataTools } from '@/modules/practice-reading/useReadingDataTools.js'
import { useDialogFocus } from './useDialogFocus.js'
import { useScrimDismiss } from './useScrimDismiss.js'
import { useEscapeClose } from './useEscapeClose.js'

const props = defineProps({ mode: String, message: Object, busy: Boolean, readOnly: Boolean })
const emit = defineEmits(['close', 'import', 'export', 'changed'])
const root = ref(null)
const archiveInput = ref(null)
const reading = useReadingDataTools()
const importing = computed(() => props.mode === 'import')
const locked = computed(() => props.busy || reading.busy.value)
const archive = ref(false)
const notice = computed(() => archive.value ? reading.message.value : props.message)
function close() {
  if (!locked.value) emit('close')
}
const scrim = useScrimDismiss(close)
useDialogFocus(root)
useEscapeClose(close)

function fullTransfer() {
  archive.value = false
  emit(props.mode)
}
function archiveTransfer() {
  if (importing.value) return archiveInput.value?.click()
  archive.value = true
  reading.exportArchive()
}
async function importArchive(event) {
  if (props.readOnly || locked.value) return
  archive.value = true
  if (await reading.importArchiveFromInput(event)) emit('changed')
}
</script>

<style scoped>
.transfer-dialog { width: min(100%, 38rem); }
.transfer-dialog .btn { margin-inline-start: auto; }
.inline-message { overflow-wrap: anywhere; }
</style>
