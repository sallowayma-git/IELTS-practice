<template>
  <div :class="['app-shell', 'atlas-source-ui', shellSkinClass]">
    <a class="a11y-skip-link" href="#app-main-content" @click.prevent="skipToMain" @auxclick.prevent>{{ t('shell.skip-to-main-content') }}</a>
    <div id="a11y-status-live" class="a11y-status-live" role="status" aria-live="polite" aria-atomic="true"></div>
    <ShuiBackground />
    <CrayonDefs v-if="showShellNav" />
    <NavBar v-if="showShellNav" />
    <main
      id="app-main-content"
      ref="mainContent"
      :class="['app-main', { 'app-main--frameless': !showShellNav, 'app-main--bleed': route.name === 'Notebook', 'app-main--compose': route.name === 'Compose' }]"
      tabindex="-1"
    >
      <router-view v-slot="{ Component }">
        <transition v-if="showRouteTransition" name="page">
          <component :is="Component" :key="routeViewKey" />
        </transition>
        <component v-else :is="Component" :key="routeViewKey" />
      </router-view>
    </main>
    <div v-if="apiKeyRecovery && route.name !== 'Evaluating'" class="inline-message inline-message-error api-key-recovery" role="alert">
      <span>{{ apiKeyRecovery }}</span>
      <SettingsLink class="btn btn-link btn-sm" :to="apiKeySettingsRoute" @click="apiKeyRecovery = ''">{{ t('shell.use-api-key-configuration') }}</SettingsLink>
      <button class="btn btn-ghost btn-sm" type="button" @click="apiKeyRecovery = ''">{{ t('settings.close') }}</button>
    </div>
    <div v-if="dbDamage" class="inline-message inline-message-error db-damage" role="alert">
      <span>{{ CORRUPT_WARNING }}</span>
      <SettingsLink class="btn btn-link btn-sm" to="/settings">{{ t('shell.go-to-settings-data') }}</SettingsLink>
    </div>
    <ChecklistHost />
    <DayMoodHost />
    <FocusClock v-if="focusSession" :session="focusSession" />
    <GuidedTour />
    <LanTakeoverOverlay />
    <UpdatePrompt :can-prompt="route.meta.allowUpdatePrompt === true" />
  </div>
</template>

<script setup>
import { t } from '@/i18n/index.js'
import { computed, onMounted, onUnmounted, ref } from 'vue'
import { syncLibrary } from '../../../plug/jiufen/library.js'
import { useRoute, useRouter } from 'vue-router'
import NavBar from './components/NavBar.vue'
import SettingsLink from './components/SettingsLink.vue'
import ShuiBackground from './components/ShuiBackground.vue'
import UpdatePrompt from './components/UpdatePrompt.vue'
import LanTakeoverOverlay from './modules/settings/LanTakeoverOverlay.vue'
import GuidedTour from './modules/onboarding/GuidedTour.vue'
import ChecklistHost from './modules/checklist/components/ChecklistHost.vue'
import DayMoodHost from './modules/day-mood/DayMoodHost.vue'
import FocusClock from './modules/focus-clock/FocusClock.vue'
import { focusSession } from './modules/focus-clock/focusClock.js'
import { startTourOnFirstRun } from './modules/onboarding/useGuidedTour.js'
import CrayonDefs from './modules/notebook/components/CrayonDefs.vue'
import { apiKeyRecoveryEvent, apiKeySettingsRoute } from './utils/api-key-recovery.js'
import { getBackupStatus } from './api/settings-repository.js'
import { isLanMode } from './utils/lan-mode.js'
import { CORRUPT_WARNING, isDamaged } from './composables/useBackupStatus.js'
import { supportsViewTransitions } from './composables/usePageTransition.js'
import { framelessRouteNames } from './config/frameless-routes.js'

let renewTimer
const mainContent = ref(null)

// The fragment belongs to Vue Router. Move focus without writing a history entry.
function skipToMain() {
  mainContent.value?.focus({ preventScroll: true })
  mainContent.value?.scrollIntoView({ block: 'nearest', inline: 'nearest' })
}

const apiKeyRecovery = ref('')
const dbDamage = ref(false)
const showApiKeyRecovery = (event) => { apiKeyRecovery.value = event.detail }
onMounted(() => {
  void syncLibrary()
  void startTourOnFirstRun(router)
  // The damage banner is a desktop concern: the host refuses backup commands on the tablet.
  if (!isLanMode()) getBackupStatus().then((status) => { dbDamage.value = isDamaged(status) }).catch(() => {})
  renewTimer = window.setInterval(syncLibrary, 30 * 60 * 1000)
  window.addEventListener(apiKeyRecoveryEvent, showApiKeyRecovery)
})
onUnmounted(() => {
  window.clearInterval(renewTimer)
  window.removeEventListener(apiKeyRecoveryEvent, showApiKeyRecovery)
})
const route = useRoute()
const router = useRouter()
// The reading exam routes own their whole viewport under the unified IELTS
// skin; neither shell skin applies, so they run under a neutral root class.
const unifiedExamRouteNames = new Set(['PracticeReading', 'PracticeReadingReview', 'PracticeReadingSuiteReview', 'PracticeListening', 'PracticeListeningReview'])
const shellSkinClass = computed(() => {
  if (unifiedExamRouteNames.has(route.name)) return 'atlas-unified'
  return showShellNav.value ? 'atlas-paper' : 'atlas-exam'
})
const showShellNav = computed(() => !framelessRouteNames.has(route.name))
const prefersReducedMotion = computed(() => {
  if (typeof window === 'undefined' || !window.matchMedia) return false
  return window.matchMedia('(prefers-reduced-motion: reduce)').matches
})
// With View Transitions the router drives the motion; <transition> is the fallback.
const showRouteTransition = computed(() => !supportsViewTransitions && showShellNav.value && !prefersReducedMotion.value)
const routeViewKey = computed(() => {
  if (route.name === 'PracticeListening' || route.name === 'PracticeListeningReview') {
    return `${route.path}:${route.query.suiteSessionId || ''}`
  }
  return route.path || String(route.name || route.fullPath)
})
</script>

<style scoped>
.db-damage {
  position: fixed;
  z-index: 101;
  inset: var(--anth-space-4) var(--anth-space-4) auto auto;
  max-width: min(34rem, calc(100vw - 2 * var(--anth-space-4)));
  background-color: var(--anth-surface-raised);
  color: var(--anth-ink);
}

.api-key-recovery {
  position: fixed;
  z-index: 100;
  inset: auto var(--anth-space-4) var(--anth-space-4) auto;
  max-width: min(30rem, calc(100vw - 2 * var(--anth-space-4)));
  background-color: var(--anth-surface-raised);
  color: var(--anth-ink);
}

.app-shell {
  min-height: 100vh;
  display: flex;
  flex-direction: column;
  background: transparent;
  color: var(--text-primary);
  position: relative;
  isolation: isolate;
}

.app-main {
  flex: 1;
  width: min(var(--shui-shell-max-width), 100%);
  margin: 0 auto;
  padding: clamp(28px, 5vw, 48px) clamp(16px, 3vw, 48px) 32px;
  position: relative;
  z-index: 1;
}

/* Notebook: the paper itself is the whole main area, so drop the gutter and
   let the route's page own its edge-to-edge background and inner centring. */
.app-main--bleed {
  display: flex;
  flex-direction: column;
  width: 100%;
  padding: 0;
}

.app-main--frameless {
  width: 100%;
  padding: 0;
}

.app-main--compose {
  padding-top: var(--anth-space-6);
}

@media (max-width: 1100px), (max-height: 800px) {
  .app-main:not(.app-main--frameless, .app-main--bleed) {
    padding-top: 12px;
  }
}

/* Exam freeze: below 900px the frameless exam main has always carried the
   legacy shell gutter. Pinned so the CD-IELTS screens stay pixel-identical. */
@media (max-width: 900px) {
  .app-main--frameless {
    padding: 22px 16px 36px;
  }

  .app-main--frameless:has(> .listening-exam) {
    padding: 0;
  }
}

.page-enter-active {
  transition: opacity var(--anth-duration-slow) var(--anth-ease-out);
}

/* The leaving page drops out of flow at once so the new page never stacks
   below it (no blank gap, no jump). */
.page-leave-active {
  display: none;
}

.page-enter-from {
  opacity: 0;
}
</style>
