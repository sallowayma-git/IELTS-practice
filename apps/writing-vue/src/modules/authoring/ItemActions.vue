<template>
  <span class="item-actions">
    <button class="btn btn-ghost btn-sm btn-icon" type="button" :disabled="index === 0"
      :title="t('authoring.move-up', { name })" :aria-label="t('authoring.move-up', { name })" @click="$emit('move', -1)">
      <DoodleIcon name="up" tone="plain" />
    </button>
    <button class="btn btn-ghost btn-sm btn-icon" type="button" :disabled="index === count - 1"
      :title="t('authoring.move-down', { name })" :aria-label="t('authoring.move-down', { name })" @click="$emit('move', 1)">
      <DoodleIcon name="down" tone="plain" />
    </button>
    <button class="btn btn-danger-ghost btn-sm btn-icon" type="button"
      :title="t('authoring.remove', { name })" :aria-label="t('authoring.remove', { name })" @click="$emit('remove')">
      <DoodleIcon name="close" tone="plain" />
    </button>
  </span>
</template>

<script setup>
import DoodleIcon from '@/components/DoodleIcon.vue'
import { t } from '@/i18n/index.js'

defineProps({
  name: { type: String, required: true },
  index: { type: Number, required: true },
  count: { type: Number, required: true }
})
defineEmits(['move', 'remove'])
</script>

<style scoped>
.item-actions { display: inline-flex; flex: none; gap: var(--anth-space-1); }
</style>
