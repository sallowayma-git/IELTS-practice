<template>
  <span v-if="lan" class="settings-link-hint">{{ hint }}</span>
  <router-link v-else v-bind="$attrs" :to="to"><slot /></router-link>
</template>

<script setup>
import { lanBlocksRoute, lanSettingsHint } from '@/utils/lan-mode.js'

// A link to Settings; the tablet has no Settings page, so it says where to finish instead.
defineOptions({ inheritAttrs: false })
defineProps({ to: { type: [String, Object], default: () => ({ name: 'Settings' }) } })
const lan = lanBlocksRoute('Settings')
const hint = lan ? lanSettingsHint() : ''
</script>

<style scoped>
.settings-link-hint {
  color: var(--anth-ink-muted);
  font-size: var(--anth-text-small-size);
}
</style>
