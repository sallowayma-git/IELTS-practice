<template>
  <aside class="co-memory" :class="`is-${card.state}`">
    <p class="co-memory__text">
      <span class="co-memory__lead">{{ t('companion.memory-lead', { name }) }}</span>{{ card.text }}
    </p>
    <div v-if="card.state === 'pending'" class="co-memory__actions">
      <button class="btn btn-primary btn-sm" type="button" :disabled="busy" @click="$emit('decide', 'confirm')">{{ t('companion.memory-confirm') }}</button>
      <button class="btn btn-secondary btn-sm" type="button" :disabled="busy" @click="$emit('decide', 'dismiss')">{{ t('companion.memory-dismiss') }}</button>
    </div>
    <p v-else class="co-memory__state">{{ card.state === 'confirmed' ? t('companion.memory-confirmed') : t('companion.memory-dismissed') }}</p>
    <p v-if="error" class="co-memory__error" role="alert">{{ error }}</p>
  </aside>
</template>

<script setup>
import { t } from '@/i18n/index.js'

defineProps({
  card: { type: Object, required: true },
  name: { type: String, default: '' },
  busy: { type: Boolean, default: false },
  error: { type: String, default: '' }
})
defineEmits(['decide'])
</script>
