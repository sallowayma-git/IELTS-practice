<template>
  <div class="mode-menu">
    <label class="sr-only" for="dictation-mode-select">{{ t('dictation.mode-label') }}</label>
    <select id="dictation-mode-select" class="select mode-menu__select" :value="mode" @change="$emit('select', $event.target.value)">
      <option v-for="id in DICTATION_MODES" :key="id" :value="id">{{ t(MODE_LABEL_KEYS[id]) }}</option>
    </select>
    <span v-if="mode === 'smart'" class="mode-menu__hint" tabindex="0" role="note" :title="t('dictation.smart-hint')" :aria-label="t('dictation.smart-hint')">?</span>
  </div>
</template>

<script setup>
import { t } from '../../../i18n/index.js'
import { MODE_LABEL_KEYS } from './dictationModes.js'
import { DICTATION_MODES } from './dictationSettings.js'

defineProps({ mode: { type: String, required: true } })
defineEmits(['select'])
</script>

<style scoped>
.mode-menu { display: inline-flex; align-items: center; gap: var(--anth-space-2); }
.mode-menu__hint { display: inline-grid; place-items: center; width: 1.4rem; height: 1.4rem; border: 1px solid var(--anth-rule); border-radius: 50%; color: var(--anth-ink-muted); cursor: help; }
</style>
