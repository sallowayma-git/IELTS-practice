<template>
  <div ref="root" class="msel">
    <button type="button" class="btn btn-secondary msel__button" :aria-expanded="open" aria-haspopup="true" @click="open = !open">
      {{ label }}<span v-if="modelValue.length" class="msel__badge">{{ modelValue.length }}</span>
    </button>
    <div v-if="open" class="msel__panel" role="group" :aria-label="label" @keydown.esc="open = false">
      <label v-for="option in options" :key="option.value" class="msel__option">
        <input type="checkbox" :checked="modelValue.includes(option.value)" @change="toggle(option.value)">
        <span>{{ option.label }}</span>
        <span class="msel__count">{{ t('dictation-mistakes.word-count', { n: option.count }) }}</span>
      </label>
      <p v-if="!options.length" class="msel__empty">{{ t('dictation-mistakes.no-options') }}</p>
    </div>
  </div>
</template>

<script setup>
import { onBeforeUnmount, onMounted, ref } from 'vue'
import { t } from '../../../i18n/index.js'

const props = defineProps({
  label: { type: String, required: true },
  options: { type: Array, required: true }, // [{ value, label, count }]
  modelValue: { type: Array, required: true }
})
const emit = defineEmits(['update:modelValue'])
const open = ref(false)
const root = ref(null)

function toggle(value) {
  const next = props.modelValue.includes(value) ? props.modelValue.filter(v => v !== value) : [...props.modelValue, value]
  emit('update:modelValue', next)
}
const close = event => { if (!root.value?.contains(event.target)) open.value = false }
onMounted(() => document.addEventListener('pointerdown', close))
onBeforeUnmount(() => document.removeEventListener('pointerdown', close))
</script>

<style scoped>
.msel { position: relative; }
.msel__badge { margin-inline-start: var(--anth-space-2); padding: 0 var(--anth-space-2); border-radius: var(--anth-radius-pill); background: var(--anth-accent-soft); color: var(--anth-accent-ink); font-size: 0.8em; }
.msel__panel { position: absolute; z-index: 20; top: calc(100% + 4px); left: 0; display: grid; gap: var(--anth-space-1); min-width: 14rem; max-height: 18rem; overflow-y: auto; padding: var(--anth-space-2); border: 1px solid var(--anth-rule); border-radius: var(--anth-radius-card); background: var(--anth-surface-raised); box-shadow: var(--anth-shadow-lg); }
.msel__option { display: flex; align-items: center; gap: var(--anth-space-2); padding: var(--anth-space-1) var(--anth-space-2); border-radius: var(--anth-radius-control); cursor: pointer; }
.msel__option:hover { background: var(--anth-surface-sunken); }
.msel__count { margin-inline-start: auto; color: var(--anth-ink-muted); font-size: 0.85em; white-space: nowrap; }
.msel__empty { margin: 0; padding: var(--anth-space-2); color: var(--anth-ink-muted); }
</style>
