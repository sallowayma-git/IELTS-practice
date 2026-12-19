<template>
  <div class="dialog-overlay" @click.self="$emit('cancel')" @keydown.esc="$emit('cancel')">
    <div class="dialog dialog-sm" role="dialog" aria-modal="true" :aria-label="title">
      <div class="dialog-header">
        <h3>{{ title }}</h3>
      </div>

      <div class="dialog-body">
        <p v-if="changed" role="alert">{{ t('settings.history-changed') }}</p>
        <p v-if="mode === 'all'" data-history-clear-count>{{ t('settings.clearable', { n: count }) }}</p>
        <p class="history-dialog__message">{{ message }}</p>
        <p>{{ t('history.full-sets-are-deleted-as-a') }}</p>
        <input
          v-if="mode === 'all'"
          v-model="typed"
          type="text"
          :placeholder="t('history.type-confirmation', { word: confirmWord })"
          class="input delete-confirm-input"
        />
      </div>

      <div class="dialog-footer">
        <button type="button" class="btn btn-secondary" @click="$emit('cancel')">{{ t('reading.cancel') }}</button>
        <button type="button" class="btn btn-danger" :disabled="!confirmed" @click="$emit('confirm')">{{ t('history.confirm-deletion') }}</button>
      </div>
    </div>
  </div>
</template>

<script setup>
import { t } from '../../../i18n/index.js'
import { computed, ref } from 'vue'


const props = defineProps({
  /** 'batch' (the selected records) | 'all' (everything in the tab) */
  mode: { type: String, required: true },
  /** Tab label for 'all' scope ('' = every activity). */
  scopeLabel: { type: String, default: '' },
  changed: Boolean,
  count: { type: Number, default: 0 }
})
defineEmits(['cancel', 'confirm'])

const typed = ref('')
const confirmWord = computed(() => t('history.confirm-deletion'))
const confirmed = computed(() => props.mode !== 'all' || typed.value === confirmWord.value)

const title = computed(() => {
  if (props.mode === 'all') return props.scopeLabel ? t('history.clear-records', { p0: (props.scopeLabel) }) : t('history.clear-all-practice-history')
  return props.mode === 'batch' ? t('history.delete-records', { p0: (props.count) }) : t('history.delete-record')
})

const message = computed(() => {
  if (props.mode === 'all') {
    const scope = props.scopeLabel ? t('history.all-records-including-those-outside-the', { p0: (props.scopeLabel) }) : t('history.all-practice-history')
    return t('history.this-permanently-deletes-type-to-continue', { p0: (scope), p1: (confirmWord.value) })
  }
  if (props.mode === 'batch') return t('history.permanently-delete-the-selected-records', { p0: (props.count) })
  return t('history.permanently-delete-this-record')
})
</script>

<style scoped>
.dialog-overlay .dialog-body {
  padding-bottom: var(--anth-space-4);
}

.history-dialog__message {
  margin: 0 0 var(--anth-space-3);
  color: var(--anth-ink-soft);
}

.delete-confirm-input {
  margin-bottom: 0;
}
</style>
