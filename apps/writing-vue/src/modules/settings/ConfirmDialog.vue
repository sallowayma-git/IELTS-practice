<template>
  <div ref="root" class="dialog-overlay" role="dialog" aria-modal="true" aria-labelledby="settings-confirm-title" v-on="scrim">
    <div class="dialog dialog-sm">
      <h3 id="settings-confirm-title" tabindex="-1">{{ state.title }}</h3>
      <p class="settings-confirm__message">{{ state.message }}</p>
      <p v-if="state.keyword">{{ t('settings.type-to-continue', { keyword: state.keyword }) }}</p>
      <input v-if="state.keyword" v-model="state.input" type="text" :aria-label="t('settings.type-to-continue', { keyword: state.keyword })" data-autofocus :placeholder="state.keyword" class="input" />
      <p v-if="state.error" class="inline-message inline-message-error" role="alert">{{ state.error }}</p>
      <div class="dialog-actions">
        <button class="btn btn-secondary" type="button" :disabled="state.busy" @click="close">{{ t('settings.cancel') }}</button>
        <button :class="['btn', state.danger ? 'btn-danger' : 'btn-primary']" type="button" :disabled="!ready" @click="execute">
          {{ state.busy ? t('settings.working') : state.confirmLabel }}
        </button>
      </div>
    </div>
  </div>
</template>

<script setup>
import { t } from '@/i18n/index.js'
import { ref } from 'vue'
import { useEscapeClose } from './useEscapeClose.js'
import { useDialogFocus } from './useDialogFocus.js'
import { useScrimDismiss } from './useScrimDismiss.js'

const props = defineProps({
  state: { type: Object, required: true },
  ready: { type: Boolean, required: true },
  close: { type: Function, required: true },
  execute: { type: Function, required: true }
})

// Mounted only while open, so it sits on top of the Esc stack above any dialog beneath.
const root = ref(null)
const scrim = useScrimDismiss(() => props.close())
// The opener is read once: the state is reset the moment the dialog closes.
const { opener, returnFocus } = props.state
useDialogFocus(root, { returnTo: () => returnFocus?.() ?? opener })
useEscapeClose(() => props.close())
</script>

<style scoped>
.settings-confirm__message { white-space: pre-line; }
</style>
