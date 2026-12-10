<template>
  <div class="settings-detail-modal prompt-editor-modal" role="dialog" aria-modal="true" :aria-label="point.label" @click.self="requestCancel">
    <section class="dialog dialog-lg settings-detail-panel prompt-editor-dialog">
      <div class="settings-detail-chrome">
        <header class="settings-detail-head">
          <div class="settings-detail-head__copy">
            <h3>{{ point.label }}</h3>
            <p class="field-help">{{ point.description }}</p>
          </div>
          <button class="btn btn-icon settings-detail-close" type="button" :aria-label="t('settings.close') + point.label" @click="requestCancel">×</button>
        </header>
      </div>

      <div class="settings-panel">
        <label class="field">
          <span class="field-label">{{ t('settings.additional-instructions') }}</span>
          <textarea
            v-model="draft"
            class="textarea prompt-editor__input"
            rows="12"
            :maxlength="limit"
            :placeholder="t('settings.enter-the-additional-instructions-you-want-the')"
          ></textarea>
        </label>
        <p :class="['prompt-editor__count', { 'is-full': draft.length >= limit }]" aria-live="polite">
          {{ draft.length }} / {{ limit }}
        </p>
        <p v-if="error" class="inline-message inline-message-error" role="alert">{{ error }}</p>
        <div v-if="discarding" class="inline-message inline-message-warning prompt-editor__discard" role="alertdialog" :aria-label="t('settings.discard-unsaved-changes')">
          <span>{{ t('settings.discard-your-unsaved-changes') }}</span>
          <button class="btn btn-secondary btn-sm" type="button" @click="discarding = false">{{ t('settings.keep-editing') }}</button>
          <button class="btn btn-danger btn-sm" type="button" @click="emit('cancel')">{{ t('settings.discard-changes') }}</button>
        </div>
        <div class="dialog-actions prompt-editor__actions">
          <button class="btn btn-ghost" type="button" :disabled="busy || !hasCustom" @click="emit('clear')">{{ t('settings.clear-custom-instructions') }}</button>
          <span class="prompt-editor__spacer"></span>
          <button class="btn btn-secondary" type="button" :disabled="busy" @click="requestCancel">{{ t('settings.cancel') }}</button>
          <button class="btn btn-primary" type="button" :disabled="busy || !changed" @click="emit('save', draft)">
            {{ busy ? t('settings.saving-2') : t('settings.save') }}
          </button>
        </div>
      </div>
    </section>
  </div>
</template>

<script setup>
import { t } from '@/i18n/index.js'
import { computed, ref } from 'vue'
import { useEscapeClose } from './useEscapeClose.js'

const props = defineProps({
  /** { id, label, group, description } */
  point: { type: Object, required: true },
  initialBody: { type: String, default: '' },
  busy: { type: Boolean, default: false },
  error: { type: String, default: '' }
})
const emit = defineEmits(['save', 'cancel', 'clear'])
useEscapeClose(requestCancel)

const limit = computed(() => props.point.maxChars)
const draft = ref(props.initialBody)
const hasCustom = computed(() => props.initialBody.trim() !== '')
const changed = computed(() => draft.value.trim() !== props.initialBody.trim())
const discarding = ref(false)

// Unsaved edits are never dropped silently: the first dismissal asks, Esc again goes back to editing.
function requestCancel() {
  if (props.busy) return
  if (discarding.value) discarding.value = false
  else if (changed.value) discarding.value = true
  else emit('cancel')
}
</script>

<style scoped>
.prompt-editor__input { width: 100%; min-height: 240px; line-height: 1.7; resize: vertical; }
.prompt-editor__count { margin: 0; color: var(--anth-ink-muted); font-size: var(--anth-text-xs); text-align: right; font-variant-numeric: tabular-nums; }
.prompt-editor__count.is-full { color: var(--anth-danger); }
.prompt-editor__actions { align-items: center; }
.prompt-editor__spacer { flex: 1; }
.prompt-editor__discard { display: flex; flex-wrap: wrap; align-items: center; gap: var(--anth-space-2); }
</style>
