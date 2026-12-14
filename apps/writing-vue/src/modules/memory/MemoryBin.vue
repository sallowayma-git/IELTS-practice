<script setup>
import { computed } from 'vue'
import { binLabel } from './memoryBins.js'
import { memoryBin } from './memoryModel.js'
import './memory-bins.css'

const props = defineProps({ review: { type: Object, default: null } })
const bin = computed(() => memoryBin(props.review))
</script>

<template>
  <span class="memory-bin" :data-memory-bin="bin">{{ binLabel(bin) }}</span>
</template>

<style scoped>
.memory-bin {
  padding: 2px 10px;
  border-radius: var(--anth-radius-chip, 999px);
  background: color-mix(in srgb, var(--bin) 22%, var(--anth-surface-raised));
  color: var(--anth-ink);
  font-size: var(--anth-text-small-size, 13px);
  font-weight: var(--anth-weight-medium);
  white-space: nowrap;
}
</style>
