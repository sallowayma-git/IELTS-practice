<template>
  <button type="button" class="setting-switch" role="switch" :aria-checked="modelValue ? 'true' : 'false'"
    :disabled="disabled" @click="emit('update:modelValue', !modelValue)">
    <span class="setting-switch__knob" />
  </button>
</template>

<script setup>
// Name it from the outside with aria-label / aria-labelledby; both fall through to the button.
defineProps({
  modelValue: { type: Boolean, default: false },
  disabled: { type: Boolean, default: false }
})
const emit = defineEmits(['update:modelValue'])
</script>

<style scoped>
.setting-switch {
  position: relative;
  flex: none;
  inline-size: 36px;
  block-size: 20px;
  /* The global 44px control minimum would stretch the track; ::after keeps the hit area. */
  min-block-size: 0;
  min-inline-size: 0;
  padding: 0;
  border: 1px solid var(--anth-card-border);
  border-radius: var(--anth-radius-pill);
  background: var(--anth-surface-sunken);
  cursor: pointer;
}

.setting-switch::after {
  content: '';
  position: absolute;
  inset: -12px -4px;
}

.setting-switch[aria-checked="true"] {
  background: var(--anth-accent);
}

.setting-switch:disabled {
  cursor: not-allowed;
  opacity: 0.6;
}

.setting-switch__knob {
  position: absolute;
  inset-block-start: 2px;
  inset-inline-start: 2px;
  inline-size: 14px;
  block-size: 14px;
  border-radius: 50%;
  background: var(--anth-ink-muted);
  transition: background-color var(--anth-duration-fast) var(--anth-ease), transform var(--anth-duration-fast) var(--anth-ease);
}

.setting-switch[aria-checked="true"] .setting-switch__knob {
  background: var(--anth-accent-contrast);
  transform: translateX(16px);
}
</style>
