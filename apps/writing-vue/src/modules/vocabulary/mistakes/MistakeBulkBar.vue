<template>
  <div v-if="count" class="bulk" :class="{ 'bulk--collapsed': collapsed }">
    <button v-if="collapsed" type="button" class="btn btn-secondary bulk__tab" :aria-label="t('dictation-mistakes.expand-bar')" @click="$emit('expand')">
      {{ count }}
    </button>
    <div v-else class="bulk__bar" role="toolbar" :aria-label="t('dictation-mistakes.bulk-label', { n: count })" :aria-busy="busy">
      <span class="bulk__label">{{ t('dictation-mistakes.bulk-label', { n: count }) }}</span>
      <button v-for="[id, text] in actions" :key="id" type="button" class="btn" :class="id === 'delete' ? 'btn-danger-ghost' : 'btn-secondary'" :disabled="busy" @click="$emit(id)">{{ text }}</button>
    </div>
  </div>
</template>

<script setup>
import { computed } from 'vue'
import { t } from '../../../i18n/index.js'

defineProps({ count: { type: Number, default: 0 }, collapsed: { type: Boolean, default: false }, busy: { type: Boolean, default: false } })
defineEmits(['dictate', 'walkman', 'favorite', 'known', 'export', 'delete', 'expand'])
const actions = computed(() => [
  ['dictate', t('dictation-mistakes.act-dictate')], ['walkman', t('dictation-mistakes.act-walkman')],
  ['favorite', t('dictation-mistakes.act-favorite')], ['known', t('dictation-mistakes.act-known')],
  ['export', t('dictation-mistakes.act-export')], ['delete', t('dictation-mistakes.act-delete')]
])
</script>

<style scoped>
.bulk { position: fixed; z-index: 30; bottom: var(--anth-space-5, 1.5rem); left: 50%; transform: translateX(-50%); }
.bulk--collapsed { left: auto; right: 0; transform: none; }
.bulk__bar { display: flex; flex-wrap: wrap; align-items: center; gap: var(--anth-space-2); padding: var(--anth-space-2) var(--anth-space-4); border: 1px solid var(--anth-rule-strong); border-radius: var(--anth-radius-pill); background: var(--anth-surface-raised); box-shadow: var(--anth-shadow-lg); }
.bulk__label { margin-inline-end: var(--anth-space-2); font-weight: var(--anth-weight-semibold); }
.bulk__tab { border-radius: var(--anth-radius-pill) 0 0 var(--anth-radius-pill); box-shadow: var(--anth-shadow-lg); }
</style>
