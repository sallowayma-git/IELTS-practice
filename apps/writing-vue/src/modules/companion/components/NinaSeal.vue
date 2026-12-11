<template>
  <span class="co-seal" :style="{ '--co-seal-size': `${size}px` }" aria-hidden="true">{{ initial }}</span>
</template>

<script setup>
import { computed } from 'vue'

const props = defineProps({
  name: { type: String, default: '' },
  size: { type: Number, default: 32 }
})

const initial = computed(() => Array.from(props.name.trim())[0]?.toUpperCase() || '·')
</script>
