<template>
  <p v-if="state === 'loading'" role="status">{{ t('reading.loading-2') }}</p>
  <MascotState v-else kind="empty" role="status"
    :title="state === 'jiufen' ? t('reading.connect-jiufen-library') : t('reading.load-idictation')"
    :desc="state === 'jiufen' ? t('reading.jiufen-guide') : t('reading.idictation-guide')">
    <router-link class="btn btn-primary" :to="{ name: 'Settings', hash: '#settings-general' }">
      {{ t('reading.open-provider-settings') }}
    </router-link>
  </MascotState>
</template>

<script setup>
import { t } from '@/i18n/index.js'
import MascotState from '@/components/mascot/MascotState.vue'

defineProps({ state: { type: String, required: true } })
</script>
