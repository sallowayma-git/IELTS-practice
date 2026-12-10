<template>
  <div class="dialog-overlay" role="dialog" aria-modal="true" aria-labelledby="settings-confirm-title" @click.self="close">
    <div class="dialog dialog-sm">
      <h3 id="settings-confirm-title">{{ state.title }}</h3>
      <p class="settings-confirm__message">{{ state.message }}</p>
      <p v-if="state.keyword">{{ t('settings.type') }} <strong>&quot;{{ state.keyword }}&quot;</strong> {{ t('settings.to-continue') }}</p>
      <input v-if="state.keyword" v-model="state.input" type="text" :aria-label="t('settings.type') + ' ' + state.keyword" :placeholder="state.keyword" class="input" />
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
import { useEscapeClose } from './useEscapeClose.js'

const props = defineProps({
  state: { type: Object, required: true },
  ready: { type: Boolean, required: true },
  close: { type: Function, required: true },
  execute: { type: Function, required: true }
})

// Mounted only while open, so it sits on top of the Esc stack above any dialog beneath.
useEscapeClose(() => props.close())
</script>

<style scoped>
.settings-confirm__message { white-space: pre-line; }
</style>
