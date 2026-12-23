<template>
  <nav class="nav-shell" :aria-label="t('shell.main-navigation')">
    <div class="nav-inner">
      <router-link to="/" class="brand-block">
        <AppLogo :size="36" />
        <span class="brand-title">{{ APP_NAME }}</span>
      </router-link>

      <div class="nav-links" data-tour="start-nav">
        <router-link
          v-for="item in navItems"
          :key="item.key"
          :to="item.to"
          class="nav-item"
          :data-tour="`start-nav-${item.key}`"
          :class="{ 'is-active': isNavActive(item), 'nav-item--settings': item.key === 'settings' }"
          :aria-current="isNavActive(item) ? 'page' : undefined"
        >
          <DoodleIcon :name="item.key" tone="plain" />
          <span class="nav-label">{{ item.label }}</span>
        </router-link>
      </div>
    </div>

    <nav v-if="activeSubItems" class="nav-sub" :aria-label="t('shell.sections', { name: activeEntry.label })">
      <div class="nav-sub-inner">
        <router-link
          v-for="sub in activeSubItems"
          :key="sub.key"
          :to="sub.to"
          class="nav-sub-item"
          :data-tour="`nav-sub-${sub.key}`"
          :class="{ 'is-active': matchesEntry(sub) }"
          :aria-current="matchesEntry(sub) ? 'page' : undefined"
        >
          {{ sub.label }}
        </router-link>
      </div>
    </nav>
  </nav>
</template>

<script setup>
import { t } from '@/i18n/index.js'
import { computed, onMounted } from 'vue'
import { useRoute } from 'vue-router'
import AppLogo from './AppLogo.vue'
import DoodleIcon from './DoodleIcon.vue'
import { useNavLayout } from '../composables/useNavLayout.js'
import { APP_NAME } from '../config/branding.js'
import { NAV_ITEMS } from '../config/nav-items.js'
import { historyReturnPath, returnLabelKey } from '../modules/history/return.js'
import { loadCompanionProfile } from '../modules/companion/composables/useCompanionProfile.js'

const route = useRoute()
const { items: navItems } = useNavLayout()

// The 教练 tab carries the coach's configured name.
onMounted(() => { loadCompanionProfile() })

function matchesEntry(entry) {
  const view = route.path === '/' && route.query.view === 'overview' ? '' : route.query.view ?? ''
  if (entry.view !== undefined && entry.view !== view) return false
  return entry.match.some((prefix) => prefix === '/' ? route.path === '/' : route.path.startsWith(prefix))
}

function isNavActive(item) {
  // A record opened from 历史 keeps 历史 lit instead of its own section.
  const origin = historyReturnPath(route)
  if (origin) return item.key === (returnLabelKey(origin) ? 'browse' : 'history')
  return matchesEntry(item) || (item.sub ?? []).some(matchesEntry)
}

// Looked up in the full catalog: hiding an entry from the bar must not drop its sub-nav on its own routes.
const activeEntry = computed(() => NAV_ITEMS.find(isNavActive) ?? null)
const activeSubItems = computed(() => activeEntry.value?.sub ?? null)
</script>

<style scoped>
.nav-shell {
  position: sticky;
  top: 0;
  z-index: var(--anth-z-nav);
  border-bottom: 1px solid var(--border-ink);
  background: var(--bg-canvas);
}

.nav-inner {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: var(--anth-space-5);
  width: min(var(--anth-shell-max-width), 100%);
  min-height: var(--anth-nav-height);
  margin: 0 auto;
  padding: 0 clamp(16px, 3vw, 48px);
}

.brand-block {
  display: inline-flex;
  align-items: center;
  gap: var(--anth-space-2);
  white-space: nowrap;
  color: var(--anth-ink-strong);
  text-decoration: none;
}

.brand-title {
  font-family: var(--anth-font-sans);
  font-size: 18px;
  font-weight: var(--anth-weight-bold);
  letter-spacing: var(--anth-tracking-tight);
}

.nav-links {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: 2px;
  padding: 4px;
  border-radius: var(--radius-pill);
  background: var(--ink-primary);
}

.nav-item {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  min-height: 34px;
  padding: 0 9px;
  border-radius: var(--radius-pill);
  color: var(--bg-surface);
  font-size: var(--anth-text-small-size);
  font-weight: var(--anth-weight-medium);
  text-decoration: none;
  white-space: nowrap;
  transition: color var(--anth-duration-fast) var(--anth-ease),
    background-color var(--anth-duration-fast) var(--anth-ease);
}

.nav-item:hover {
  background: var(--ink-secondary);
  color: var(--bg-surface);
}

.nav-item.is-active {
  background: var(--accent-mustard);
  color: var(--ink-primary);
}

.nav-item--settings {
  --doodle-size: 22px;
}

.nav-item:focus-visible {
  outline: 2px solid var(--accent-sky);
  outline-offset: -2px;
}

/* Secondary row for entries with `sub`; same frame as .nav-inner. */
.nav-sub {
  border-top: 1px solid var(--anth-rule);
  background: var(--bg-surface);
}

.nav-sub-inner {
  display: flex;
  align-items: stretch;
  gap: clamp(16px, 2.6vw, 32px);
  width: min(var(--anth-shell-max-width), 100%);
  height: 40px;
  margin: 0 auto;
  padding: 0 clamp(16px, 3vw, 48px);
}

.nav-sub-item {
  display: inline-flex;
  align-items: center;
  border-bottom: 2px solid transparent;
  color: var(--anth-ink-muted);
  font-size: var(--anth-text-small-size);
  font-weight: var(--anth-weight-medium);
  text-decoration: none;
  white-space: nowrap;
  transition: color var(--anth-duration-fast) var(--anth-ease), border-color var(--anth-duration-fast) var(--anth-ease);
}

.nav-sub-item:hover {
  color: var(--anth-ink-strong);
}

.nav-sub-item.is-active {
  border-bottom-color: var(--accent-vermilion);
  color: var(--anth-ink);
}

.nav-sub-item:focus-visible {
  outline-offset: -2px;
}

@media (max-width: 640px) {
  .nav-inner {
    flex-direction: column;
    align-items: stretch;
    gap: 8px;
    padding: 8px 12px;
  }

  .nav-links {
    justify-content: space-between;
    gap: 0;
  }

  .nav-item {
    min-height: 44px;
    justify-content: center;
    flex: 1 1 0;
    gap: 2px;
    padding-inline: 4px;
    font-size: 12px;
  }

  .nav-item:not(.nav-item--settings) .doodle-icon {
    display: none;
  }

  .nav-sub-inner {
    padding: 0 16px;
  }
}
@media (max-width: 360px) {
  .nav-item { padding-inline: 2px; }
  .nav-item--settings .doodle-icon { display: none; }
}
</style>
