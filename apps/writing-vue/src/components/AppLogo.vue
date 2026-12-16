<template>
  <img class="app-logo" :src="uiTheme === 'nina' ? ninaLogo : APP_LOGO" alt="" :width="size" :height="size" draggable="false" />
</template>

<script setup>
import { APP_LOGO } from '@/config/branding.js'
import { uiTheme } from '@/composables/appearance.js'
import ninaLogo from '@/assets/branding/nina.svg'

defineProps({ size: { type: Number, required: true } })
</script>

<style scoped>
.app-logo {
  display: block;
  flex: none;
  border-radius: 22%;
}
</style>
