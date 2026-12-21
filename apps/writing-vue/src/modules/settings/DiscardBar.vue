<template>
  <div class="inline-message inline-message-warning discard-bar" role="alertdialog" :aria-label="label">
    <span>{{ message }}</span>
    <button class="btn btn-secondary btn-sm" type="button" @click="keep">{{ keepLabel }}</button>
    <button class="btn btn-danger btn-sm" type="button" @click="emit('confirm')">{{ confirmLabel }}</button>
  </div>
</template>

<script setup>
import { nextTick } from 'vue'
import { focusFirstUsable } from '@/composables/useModal.js'

const props = defineProps({
  label: { type: String, required: true },
  message: { type: String, required: true },
  keepLabel: { type: String, required: true },
  confirmLabel: { type: String, required: true },
  /** Where "keep editing" puts focus (the field being edited); falls back to what had focus before the bar opened. */
  returnFocus: { type: Function, default: null }
})
const emit = defineEmits(['keep', 'confirm'])
const opener = document.activeElement

// The bar's own button is removed by `keep`, so focus has to be handed back explicitly.
function keep() {
  emit('keep')
  void nextTick(() => focusFirstUsable(props.returnFocus?.(), opener))
}
</script>

<style scoped>
.discard-bar { display: flex; flex-wrap: wrap; align-items: center; gap: var(--anth-space-2); }
</style>
