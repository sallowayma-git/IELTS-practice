<template>
  <div v-if="steps.length" class="co-trail">
    <ToolLine v-if="steps.length === 1" :step="steps[0]" />
    <template v-else>
      <button class="co-trail__toggle" type="button" :aria-expanded="open" @click="open = !open">
        <span aria-hidden="true">{{ open ? '▾' : '▸' }}</span>
        {{ t('companion.consulted', { count: steps.length }) }}
      </button>
      <div v-if="open" class="co-trail__list">
        <ToolLine v-for="step in steps" :key="step.callId" :step="step" />
      </div>
    </template>
  </div>
</template>

<script setup>
import { computed, ref } from 'vue'
import { t } from '@/i18n/index.js'
import ToolLine from './ToolLine.vue'

// Persisted trail: [{ callId, tool, label, summary?, ok }].
const props = defineProps({ trail: { type: Array, default: () => [] } })

const open = ref(false)
const steps = computed(() => props.trail.map((step) => ({ ...step, state: step.ok ? 'done' : 'failed' })))
</script>
