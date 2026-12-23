<template>
  <div class="suite-end-notice" role="alert" data-suite-end-notice>
    <strong v-if="locked">{{ t('reading.suite-answers-sent') }}</strong>
    <button v-if="canRetry" type="button" class="btn btn-primary" :disabled="submitting || ending" @click="$emit('retry')">{{ t('reading.suite-retry-submit') }}</button>
    <button v-if="canEnd" type="button" class="btn btn-secondary" :disabled="submitting || ending" @click="$emit('end')">{{ ending ? t('reading.suite-ending') : t('reading.end-this-set') }}</button>
  </div>
</template>

<script setup>
import { t } from '../i18n/index.js'

defineProps({
  locked: { type: Boolean, default: false },
  canEnd: { type: Boolean, default: true },
  canRetry: { type: Boolean, default: true },
  submitting: { type: Boolean, default: false },
  ending: { type: Boolean, default: false }
})
defineEmits(['retry', 'end'])
</script>

<style scoped>
.suite-end-notice { display: flex; flex-wrap: wrap; align-items: center; justify-content: center; gap: 12px; padding: 8px 16px; }
</style>
