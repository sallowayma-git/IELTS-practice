<template>
  <div ref="root" class="settings-detail-modal prompt-editor-modal" role="dialog" aria-modal="true" :aria-label="point.label" v-on="scrim">
    <section class="dialog dialog-lg settings-detail-panel prompt-editor-dialog">
      <div class="settings-detail-chrome">
        <header class="settings-detail-head">
          <div class="settings-detail-head__copy">
            <h3>{{ point.label }}</h3>
            <p class="field-help">{{ point.description }}</p>
          </div>
          <button class="btn btn-icon settings-detail-close" type="button" :aria-label="t('settings.close-named', { label: point.label })" @click="requestCancel">×</button>
        </header>
      </div>

      <div class="settings-panel">
        <label class="field">
          <span class="field-label">{{ t('settings.additional-instructions') }}</span>
          <textarea
            ref="textareaEl"
            v-model="draft"
            class="textarea prompt-editor__input"
            rows="12"
            data-autofocus
            :maxlength="limit"
            :placeholder="t('settings.enter-the-additional-instructions-you-want-the')"
          ></textarea>
        </label>
        <p :class="['prompt-editor__count', { 'is-full': draft.length >= limit }]">{{ draft.length }} / {{ limit }}</p>
        <p class="sr-only" aria-live="polite">{{ nearLimit ? `${draft.length} / ${limit}` : '' }}</p>
        <p v-if="error" class="inline-message inline-message-error" role="alert">{{ error }}</p>
        <DiscardBar
          v-if="discarding"
          :label="t('settings.discard-unsaved-changes')"
          :message="t('settings.discard-your-unsaved-changes')"
          :keep-label="t('settings.keep-editing')"
          :confirm-label="t('settings.discard-changes')"
          :return-focus="() => textareaEl"
          @keep="discarding = false"
          @confirm="emit('cancel')"
        />
        <DiscardBar
          v-else-if="clearing"
          :label="t('settings.clear-custom-confirm')"
          :message="t('settings.clear-custom-confirm-message')"
          :keep-label="t('settings.keep')"
          :confirm-label="t('settings.clear')"
          :return-focus="() => clearBtn"
          @keep="clearing = false"
          @confirm="emit('clear')"
        />
        <div class="dialog-actions prompt-editor__actions">
          <button ref="clearBtn" class="btn btn-ghost" type="button" :disabled="busy || !hasCustom" @click="clearing = true">{{ t('settings.clear-custom-instructions') }}</button>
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
import DiscardBar from './DiscardBar.vue'
import { useDialogFocus } from './useDialogFocus.js'
import { useScrimDismiss } from './useScrimDismiss.js'
import { useEscapeClose } from './useEscapeClose.js'

const props = defineProps({
  /** { id, label, group, description } */
  point: { type: Object, required: true },
  initialBody: { type: String, default: '' },
  busy: { type: Boolean, default: false },
  error: { type: String, default: '' }
})
const emit = defineEmits(['save', 'cancel', 'clear'])
const root = ref(null)
const textareaEl = ref(null)
const clearBtn = ref(null)
const scrim = useScrimDismiss(requestCancel)
useDialogFocus(root)
useEscapeClose(requestCancel)

const limit = computed(() => props.point.maxChars)
const draft = ref(props.initialBody)
const hasCustom = computed(() => props.initialBody.trim() !== '')
const changed = computed(() => draft.value.trim() !== props.initialBody.trim())
const discarding = ref(false)
const clearing = ref(false)
// The count is announced only once the limit is close, not on every keystroke.
const nearLimit = computed(() => draft.value.length >= limit.value * 0.9)

// Unsaved edits are never dropped silently: the first dismissal asks, Esc again goes back to editing.
function requestCancel() {
  if (props.busy) return
  if (clearing.value) clearing.value = false
  else if (discarding.value) discarding.value = false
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
</style>
