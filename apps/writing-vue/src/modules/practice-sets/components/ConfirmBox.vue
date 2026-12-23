<template>
  <Teleport to="body">
    <div class="atlas-paper">
      <div ref="root" class="dialog-overlay" role="dialog" aria-modal="true" :aria-label="title" v-on="scrim">
        <div class="dialog dialog-sm">
          <h3>{{ title }}</h3>
          <p>{{ message }}</p>
          <div class="dialog-actions">
            <button type="button" class="btn btn-secondary" data-autofocus @click="$emit('close')">{{ t('sets.cancel') }}</button>
            <button type="button" class="btn btn-danger" :disabled="busy" @click="$emit('confirm')">{{ confirmLabel }}</button>
          </div>
        </div>
      </div>
    </div>
  </Teleport>
</template>

<script setup>
import { ref } from 'vue'
import { t } from '@/i18n/index.js'
import { useModal } from '@/composables/useModal.js'

defineProps({
  title: { type: String, required: true },
  message: { type: String, required: true },
  confirmLabel: { type: String, required: true },
  busy: { type: Boolean, default: false }
})
const emit = defineEmits(['close', 'confirm'])
const root = ref(null)
const { scrim } = useModal({ root, close: () => emit('close'), escape: true })
</script>
