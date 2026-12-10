<template>
  <p class="co-tool" :class="`is-${step.state}`">
    <span class="co-tool__mark" aria-hidden="true">{{ mark }}</span>
    <span class="co-tool__text">{{ text }}</span>
  </p>
</template>

<script setup>
import { computed } from 'vue'
import { t } from '@/i18n/index.js'

// step: { state: 'running'|'done'|'failed', label, summary? }
const props = defineProps({ step: { type: Object, required: true } })

const mark = computed(() => ({ running: '✎', done: '✓', failed: '✗' })[props.step.state])
const text = computed(() => {
  const { state, label, summary } = props.step
  if (state === 'running') return `${label}…`
  if (state === 'failed') return t('companion.tool-failed', { label })
  return summary || label
})
</script>
