<template>
  <p class="co-tool" :class="`is-${step.state}`" :title="reason || undefined">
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
// Rows saved before the label was stored plain end in "失败" and repeat it as their summary.
const plainLabel = computed(() => props.step.label.replace(/失败$/, ''))
const failed = computed(() => props.step.state === 'failed')
const reason = computed(() => {
  const { label, summary } = props.step
  return failed.value && summary && summary !== label ? summary : ''
})
const text = computed(() => {
  const { state, label, summary } = props.step
  if (state === 'running') return `${label}…`
  if (failed.value) return t('companion.tool-failed', { label: plainLabel.value })
  return summary || label
})
</script>
