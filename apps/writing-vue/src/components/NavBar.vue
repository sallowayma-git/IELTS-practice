<template>
  <nav class="nav-shell" aria-label="主导航">
    <div class="nav-inner">
      <router-link to="/" class="brand-block">
        <DoodleIcon name="spark" tone="vermilion" />
        <span class="brand-title">IELTS Atlas</span>
      </router-link>

      <div class="nav-links">
        <router-link
          v-for="item in navItems"
          :key="item.key"
          :to="item.to"
          class="nav-item"
          :class="{ 'is-active': isNavActive(item), 'nav-item--settings': item.key === 'settings' }"
          :aria-current="isNavActive(item) ? 'page' : undefined"
        >
          <DoodleIcon :name="item.key" :tone="item.key === 'settings' ? 'pink' : 'plain'" />
          <span class="nav-label">{{ item.label }}</span>
        </router-link>
      </div>
    </div>

    <nav v-if="activeSubItems" class="nav-sub" aria-label="题库分类">
      <div class="nav-sub-inner">
        <router-link
          v-for="sub in activeSubItems"
          :key="sub.key"
          :to="sub.to"
          class="nav-sub-item"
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
import { computed } from 'vue'
import { useRoute } from 'vue-router'
import DoodleIcon from './DoodleIcon.vue'
import { featureFlags } from '../config/feature-flags.js'
import { historyReturnPath } from '../modules/history/return.js'

const route = useRoute()

// Each entry owns the path prefixes it represents; the first match wins.
// Library entries share route '/' and are told apart by their `view` query.
// `sub` entries render as a second row while their parent is active.
const libraryView = (view) => ({ path: '/', query: view === 'overview' ? {} : { view } })

const navItems = [
  { key: 'overview', to: libraryView('overview'), label: '总览', match: ['/'], view: 'overview' },
  {
    key: 'browse',
    to: libraryView('browse'),
    label: '题库',
    match: ['/'],
    view: 'browse',
    sub: [
      { key: 'reading', to: libraryView('browse'), label: '阅读', match: ['/'], view: 'browse' },
      { key: 'writing', to: '/topics', label: '写作', match: ['/topics', '/writing', '/evaluating/', '/result/'] },
      { key: 'listening', to: '/listening', label: '听力', match: ['/listening'] }
    ]
  },
  ...(featureFlags.learnerModelV1
    ? [{ key: 'learner', to: '/reading/learner', label: '技能', match: ['/reading/learner'] }]
    : []),
  { key: 'notebook', to: '/notebook', label: '札记', match: ['/notebook'] },
  { key: 'vocabulary', to: '/vocabulary', label: '生词', match: ['/vocabulary'] },
  { key: 'history', to: '/history', label: '历史', match: ['/history'] },
  { key: 'more', to: libraryView('more'), label: '更多', match: ['/'], view: 'more' },
  { key: 'settings', to: '/settings', label: '设置', match: ['/settings'] }
]

function matchesEntry(entry) {
  if (entry.view && entry.view !== (route.query.view || 'overview')) return false
  return entry.match.some((prefix) => prefix === '/' ? route.path === '/' : route.path.startsWith(prefix))
}

function isNavActive(item) {
  // A record opened from 历史 keeps 历史 lit instead of its own section.
  if (historyReturnPath(route)) return item.key === 'history'
  return matchesEntry(item) || (item.sub ?? []).some(matchesEntry)
}

const activeEntry = computed(() => navItems.find(isNavActive) ?? null)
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
  --doodle-size: 30px;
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
</style>
