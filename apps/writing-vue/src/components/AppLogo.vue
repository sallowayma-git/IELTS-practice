<template>
  <img class="app-logo" :src="APP_LOGO" alt="" :width="size" :height="size" draggable="false" />
</template>

<script setup>
import { APP_LOGO } from '@/config/branding.js'

defineProps({ size: { type: Number, required: true } })
</script>

<style scoped>
.app-logo {
  display: block;
  flex: none;
  border-radius: 22%;
}
</style>
