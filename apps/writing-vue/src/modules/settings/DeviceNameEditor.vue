<template>
  <div class="sync-local" data-sync-local>
    <div class="setting-row">
      <div class="setting-row__copy">
        <strong aria-live="polite" :title="localId">
          {{ t('sync.local') }} · <bdi data-device-name>{{ name }}</bdi>
          <small v-if="localId">· {{ localId.slice(-6).toUpperCase() }}</small>
        </strong>
        <span v-if="localId && addresses?.length">{{ addresses.join(' / ') }}</span>
      </div>
      <div v-if="!editing" class="setting-row__control">
        <button ref="shuffle" type="button" class="btn btn-secondary btn-sm" data-name-shuffle
          :disabled="saving" :title="t('sync.shuffleHelp')" @click="save()">
          <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor"
            stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
            <path d="M21 4v6h-6M3 20v-6h6M20.7 10A9 9 0 0 0 4.3 7.4M3.3 14a9 9 0 0 0 16.4 2.6" />
          </svg>
          {{ t('sync.shuffle') }}
        </button>
        <button ref="edit" type="button" class="btn btn-secondary btn-sm" data-name-edit
          :disabled="saving" @click="begin">{{ t('sync.rename') }}</button>
      </div>
    </div>
    <form v-if="editing" @submit.prevent="save(draft.trim())" @keydown.esc.stop="cancel">
      <div class="form-actions">
        <input ref="input" v-model="draft" class="input" autocomplete="off" spellcheck="false"
          :aria-label="t('sync.deviceName')" aria-describedby="device-name-help" :aria-invalid="!valid"
          :disabled="saving" @input="failed = false" />
        <button type="submit" class="btn btn-primary btn-sm" :disabled="!valid || saving">{{ t('common.save') }}</button>
        <button type="button" class="btn btn-secondary btn-sm" :disabled="saving" @click="cancel">{{ t('common.cancel') }}</button>
      </div>
      <p id="device-name-help" class="field-help" :class="{ 'inline-message-error': !valid }">
        {{ valid ? t('sync.nameHelp') : t('sync.invalidName') }}
      </p>
    </form>
    <p v-if="failed" class="inline-message inline-message-error" role="alert">{{ t('sync.nameFailed') }}</p>
  </div>
</template>

<script setup>
import { computed, nextTick, ref } from 'vue'
import { t } from '@/i18n/index.js'
import { validDeviceName } from './deviceName.js'

const props = defineProps({ name: String, localId: String, addresses: Array, saveName: Function })
const editing = ref(false)
const draft = ref('')
const saving = ref(false)
const failed = ref(false)
const input = ref(null)
const edit = ref(null)
const shuffle = ref(null)
const valid = computed(() => validDeviceName(draft.value))

async function begin() {
  draft.value = props.name
  failed.value = false
  editing.value = true
  await nextTick()
  input.value?.focus()
  input.value?.select()
}

async function cancel(event) {
  if (saving.value || event.isComposing || event.keyCode === 229) return
  failed.value = false
  editing.value = false
  await nextTick()
  edit.value?.focus()
}

async function save(value) {
  if (saving.value || (editing.value && !valid.value)) return
  saving.value = true
  failed.value = false
  try {
    await props.saveName(value)
    editing.value = false
  } catch {
    failed.value = true
  } finally {
    saving.value = false
    await nextTick()
    const target = editing.value ? input : value === undefined ? shuffle : edit
    target.value?.focus({ preventScroll: true })
  }
}
</script>

<style scoped>
.sync-local .setting-row { padding-block-start: 0; gap: var(--anth-space-2); }
.setting-row__copy { overflow-wrap: anywhere; }
.setting-row__control { margin-inline-start: auto; }
small { margin-inline-start: .3em; font-family: var(--anth-font-mono); color: var(--anth-ink-muted); white-space: nowrap; }
form { padding-block-end: var(--anth-space-3); }
input { flex: 1 1 12rem; min-width: 0; }
.field-help { margin: var(--anth-space-1) 0 0; }
@media (max-width: 440px) {
  .form-actions { justify-content: flex-end; }
  input { flex-basis: 100%; }
}
</style>
