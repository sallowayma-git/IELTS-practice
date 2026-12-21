<template>
  <div ref="root" class="vmenu">
    <button type="button" class="btn btn-secondary" :aria-expanded="open" aria-haspopup="true" :aria-label="t('dictation-mistakes.view-options')" :title="t('dictation-mistakes.view-options')" @click="open = !open">
      <svg viewBox="0 0 24 24" width="18" height="18" fill="none" stroke="currentColor" stroke-width="1.8" aria-hidden="true"><path d="M2 12s3.6-7 10-7 10 7 10 7-3.6 7-10 7S2 12 2 12z" /><circle cx="12" cy="12" r="3" /></svg>
    </button>
    <div v-if="open" class="vmenu__panel" role="group" :aria-label="t('dictation-mistakes.view-options')" @keydown.esc="open = false">
      <label v-for="[key, text] in rows" :key="key" class="vmenu__row">
        <input type="checkbox" :checked="view[key]" @change="$emit('toggle', key)">
        <span>{{ text }}</span>
      </label>
    </div>
  </div>
</template>

<script setup>
import { computed, onBeforeUnmount, onMounted, ref } from 'vue'
import { t } from '../../../i18n/index.js'

defineProps({ view: { type: Object, required: true } })
defineEmits(['toggle'])
const open = ref(false)
const root = ref(null)
const rows = computed(() => [
  ['showWord', t('dictation-mistakes.show-word')],
  ['showMeaning', t('dictation-mistakes.show-meaning')],
  ['showWrong', t('dictation-mistakes.show-wrong')]
])
const close = event => { if (!root.value?.contains(event.target)) open.value = false }
onMounted(() => document.addEventListener('pointerdown', close))
onBeforeUnmount(() => document.removeEventListener('pointerdown', close))
</script>

<style scoped>
.vmenu { position: relative; }
.vmenu__panel { position: absolute; z-index: 20; top: calc(100% + 4px); right: 0; display: grid; gap: var(--anth-space-1); min-width: 11rem; padding: var(--anth-space-2); border: 1px solid var(--anth-rule); border-radius: var(--anth-radius-card); background: var(--anth-surface-raised); box-shadow: var(--anth-shadow-lg); }
.vmenu__row { display: flex; align-items: center; gap: var(--anth-space-2); padding: var(--anth-space-1) var(--anth-space-2); cursor: pointer; }
</style>
