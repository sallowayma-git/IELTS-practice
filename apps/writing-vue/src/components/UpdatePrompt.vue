<template>
  <div v-if="canPrompt && updates.state.promptVisible" class="update-prompt card" role="status" aria-live="polite">
    <div class="update-prompt__copy">
      <strong>{{ title }}</strong>
      <span>{{ detail }}</span>
    </div>
    <div class="update-prompt__actions">
      <button class="btn btn-secondary btn-sm" type="button" @click="updates.snoozePrompt()">{{ t('updates.remind-me-in-three-days') }}</button>
      <button class="btn btn-primary btn-sm" type="button" @click="openUpdates">{{ t('updates.view') }}</button>
    </div>
  </div>
</template>

<script setup>
import { t } from '@/i18n/index.js'
import { computed, onMounted } from 'vue'
import { useRouter } from 'vue-router'
import { useAppUpdates, AUTO_CHECK_KEY } from '@/composables/useAppUpdates.js'
import { readPreferenceStrict } from '@/composables/useTauriPreferences.js'

defineProps({ canPrompt: Boolean })
const router = useRouter()
const updates = useAppUpdates()

const title = computed(() => {
  const app = updates.state.status?.app
  if (updates.appTier.value === 'reinstall') return t('updates.version-requires-a-reinstall', { p0: (app?.latestVersion) })
  if (updates.appTier.value === 'ota') return t('updates.version-is-available', { p0: (app?.latestVersion) })
  return t('updates.question-bank-updates-are-available')
})

const detail = computed(() => {
  if (updates.appTier.value === 'reinstall') return t('updates.open-the-download-page-install-the-new')
  if (updates.appTier.value === 'ota') return t('updates.download-the-update-now-and-install-it')
  return t('updates.question-banks-available-to-update-no-restart', { p0: (updates.availableContent.value.length) })
})

function openUpdates() {
  updates.dismissPrompt()
  router.push({ name: 'Settings', query: { updates: String(Date.now()) } }).catch(() => {})
}

// The setting is read when the delayed check fires (not at mount, so page
// read contracts stay unchanged). If it cannot be read, stay quiet.
onMounted(() => {
  updates.scheduleStartupCheck(
    async () => (await readPreferenceStrict(AUTO_CHECK_KEY, true)) !== false
  )
})
</script>

<style scoped>
.update-prompt {
  position: fixed;
  right: 16px;
  bottom: 16px;
  z-index: var(--anth-z-overlay, 1000);
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 12px;
  max-width: min(420px, calc(100vw - 32px));
  padding: 14px 16px;
  box-shadow: var(--shadow-md);
}

.update-prompt__copy {
  display: grid;
  gap: 2px;
  flex: 1 1 200px;
}

.update-prompt__copy span {
  color: var(--text-secondary);
  font-size: 0.875rem;
}

.update-prompt__actions {
  display: flex;
  gap: 8px;
}
</style>
