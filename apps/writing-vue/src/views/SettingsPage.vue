<template>
  <div id="settings-view" class="settings-page view active" data-writing-settings>
    <header class="page-header has-rule">
      <p class="page-header-kicker">{{ t('settings.preferences-and-data') }}</p>
      <h1>{{ t('settings.settings') }}</h1>
      <p class="page-header-desc">{{ t('settings.configure-evaluations-manage-local-data-and-view') }}</p>
    </header>

    <div class="settings-layout">
      <nav class="tabs is-vertical settings-rail" :aria-label="t('settings.settings-sections')">
        <p class="settings-rail__title">{{ t('settings.sections') }}</p>
        <button v-for="entry in RAIL" :key="entry.id" class="tab" type="button" @click="jumpToSection(entry.id)">{{ entry.label }}</button>
      </nav>

      <div class="settings-sections">
        <SoulSettings :key="restoreCount" />
        <AiCard :reload-token="restoreCount" />
        <AppearanceCard />
        <DataCard :app-version="appVersion" @restored="restoreCount += 1" />
        <GeneralCard @onboarding="startTour()" />
        <AboutCard @version="appVersion = $event" @updates="updateDialogOpen = true" />
      </div>
    </div>

    <UpdateManagerDialog v-if="updateDialogOpen" :app-version="appVersion" @close="updateDialogOpen = false" />
    <ConfirmDialog v-if="confirm.visible" :state="confirm" :ready="confirmReady" :close="closeConfirm" :execute="executeConfirm" />
  </div>
</template>

<script setup>
import { t } from '@/i18n/index.js'
import { onMounted, ref, watch } from 'vue'
import { useRoute } from 'vue-router'
import SoulSettings from '@/modules/notebook/components/SoulSettings.vue'
import AboutCard from '@/modules/settings/AboutCard.vue'
import AiCard from '@/modules/settings/AiCard.vue'
import AppearanceCard from '@/modules/settings/AppearanceCard.vue'
import ConfirmDialog from '@/modules/settings/ConfirmDialog.vue'
import DataCard from '@/modules/settings/DataCard.vue'
import GeneralCard from '@/modules/settings/GeneralCard.vue'
import { startTour } from '@/modules/onboarding/useGuidedTour.js'
import UpdateManagerDialog from '@/modules/settings/UpdateManagerDialog.vue'
import { provideSettingsConfirm } from '@/modules/settings/useSettingsConfirm.js'
import '@/modules/settings/styles/settings.css'

// Rail entries, in page order.
const RAIL = [
  { id: 'settings-soul', get label() { return t('settings.about-you') } },
  { id: 'settings-ai', get label() { return t('settings.ai-and-evaluation') } },
  { id: 'settings-appearance', get label() { return t('settings.appearance') } },
  { id: 'settings-data', get label() { return t('settings.data') } },
  { id: 'settings-general', get label() { return t('settings.general') } },
  { id: 'settings-info', get label() { return t('settings.about') } }
]

const route = useRoute()
const { state: confirm, ready: confirmReady, close: closeConfirm, execute: executeConfirm } = provideSettingsConfirm()
const appVersion = ref('')
const updateDialogOpen = ref(false)
// Bumped after a restore replaced stored data, so cards re-read it.
const restoreCount = ref(0)

// Rail links: scroll the settings card into view. Hash routing means no href anchors.
function jumpToSection(id) {
  document.getElementById(id)?.scrollIntoView({ behavior: 'smooth', block: 'start' })
}

onMounted(() => {
  // Deep links such as the library's 管理 button land on their section.
  if (route.hash) jumpToSection(route.hash.slice(1))
  // The startup update prompt links here with ?updates=1.
  if (route.query.updates) updateDialogOpen.value = true
})

watch(() => route.hash, hash => {
  if (hash) jumpToSection(hash.slice(1))
})

watch(() => route.query.updates, (value) => {
  if (value) updateDialogOpen.value = true
})
</script>

<style scoped>
/* Settings: page header, section rail, ruled cards. Rows and dialogs share
 * modules/settings/styles/settings.css; this block only lays out the page. */
.settings-layout {
  display: grid;
  grid-template-columns: calc(var(--anth-sidebar-w) * 0.75) minmax(0, 1fr);
  gap: var(--anth-space-7);
  align-items: start;
  min-width: 0;
}

/* The rail is a floating table of contents: it stays below the site nav while
 * the sections scroll, instead of sliding out under it. */
.settings-page .settings-rail.tabs.is-vertical {
  position: sticky;
  top: calc(var(--anth-nav-height) + var(--anth-space-4));
  z-index: var(--anth-z-sticky);
  align-self: start;
  max-height: calc(100vh - var(--anth-nav-height) - var(--anth-space-6));
  overflow-y: auto;
  padding: var(--anth-space-3);
  border: 1px solid var(--anth-card-border);
  border-radius: var(--anth-radius-card);
  background: var(--anth-surface-raised);
  box-shadow: var(--anth-shadow-1);
}

.settings-rail__title {
  margin: 0 0 var(--anth-space-1);
  padding: 0 12px;
  color: var(--anth-ink-muted);
  font-family: var(--anth-font-sans);
  font-size: var(--anth-text-caption-size);
  font-weight: var(--anth-weight-semibold);
  letter-spacing: var(--anth-tracking-caption);
  text-transform: uppercase;
}

.settings-sections { display: grid; gap: var(--anth-space-5); min-width: 0; }

@media (max-width: 1100px), (max-height: 800px) {
  .settings-layout { grid-template-columns: minmax(0, 1fr); gap: var(--anth-space-3); }

  .settings-page .settings-rail.tabs.is-vertical {
    position: static;
    flex-direction: row;
    overflow-x: auto;
    padding: 0;
    border: 0;
    border-bottom: 1px solid var(--anth-rule);
    border-radius: 0;
    background: transparent;
    box-shadow: none;
    max-height: none;
  }

  .settings-page .settings-rail.tabs.is-vertical .tab { flex: none; height: 40px; }
  .settings-page .settings-rail.tabs.is-vertical .tab:is(:hover, .is-active) { background: var(--anth-accent-subtle); }
  .settings-rail__title { display: none; }
}
</style>
