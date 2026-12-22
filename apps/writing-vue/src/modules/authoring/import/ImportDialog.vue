<template>
  <!-- Mounted only while open, so useModal's focus and Escape follow the dialog. -->
  <ImportPanel v-if="open" @close="emit('close')" @imported="emit('imported', $event)" />
</template>

<script setup>
import ImportPanel from './ImportPanel.vue'

defineProps({ open: { type: Boolean, required: true } })
const emit = defineEmits(['close', 'imported'])
</script>
