<template>
  <div ref="root" class="settings-detail-modal" role="dialog" aria-modal="true" aria-labelledby="device-dialog-title" v-on="scrim">
    <section class="dialog dialog-lg settings-detail-panel device-sync-dialog">
      <div class="settings-detail-chrome">
        <header class="settings-detail-head">
          <h3 id="device-dialog-title">{{ t('sync.title') }}</h3>
          <button class="btn btn-icon settings-detail-close" type="button" :aria-label="t('sync.dismiss')" @click="close">×</button>
        </header>
      </div>
      <div class="settings-panel">
        <slot />
      </div>
    </section>
  </div>
</template>

<script setup>
import { ref } from 'vue'
import { t } from '@/i18n/index.js'
import { useDialogFocus } from './useDialogFocus.js'
import { useScrimDismiss } from './useScrimDismiss.js'
import { useEscapeClose } from './useEscapeClose.js'

const emit = defineEmits(['close'])
const root = ref(null)
const close = () => emit('close')
const scrim = useScrimDismiss(close)
useDialogFocus(root)
useEscapeClose(close)
</script>

<style scoped>
.device-sync-dialog { overscroll-behavior: contain; }
.device-sync-dialog .settings-panel { display: block; padding-top: 0; }
</style>
