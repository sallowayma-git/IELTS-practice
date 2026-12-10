<template>
  <section id="settings-appearance" class="card settings-card" aria-labelledby="settings-appearance-title">
    <div class="settings-card__head">
      <h2 id="settings-appearance-title">{{ t('appearance.section') }}</h2>
      <p class="field-help">{{ t('appearance.navHelp') }}</p>
    </div>

    <div class="setting-row">
      <div class="setting-row__copy">
        <strong id="appearance-theme-label">{{ t('appearance.theme') }}</strong>
      </div>
      <div class="setting-row__control">
        <div class="segmented" role="group" aria-labelledby="appearance-theme-label">
          <button v-for="option in THEMES" :key="option.value" type="button" class="segmented-item"
            :aria-pressed="uiTheme === option.value ? 'true' : 'false'" :data-appearance-theme="option.value"
            :disabled="savingAppearance" @click="change('theme', option.value)">
            {{ t(option.label) }}
          </button>
        </div>
      </div>
    </div>

    <div class="setting-row">
      <div class="setting-row__copy">
        <strong id="appearance-language-label">{{ t('appearance.language') }}</strong>
      </div>
      <div class="setting-row__control">
        <div class="segmented" role="group" aria-labelledby="appearance-language-label">
          <button v-for="option in LOCALES" :key="option.value" type="button" class="segmented-item"
            :lang="option.value" :aria-pressed="uiLocale === option.value ? 'true' : 'false'"
            :data-appearance-locale="option.value" :disabled="savingAppearance" @click="change('locale', option.value)">
            {{ option.label }}
          </button>
        </div>
      </div>
    </div>

    <p v-if="appearanceError" class="field-help appearance-error" role="alert">{{ appearanceError }}</p>

    <div class="setting-row appearance-row">
      <div class="appearance-row__head">
        <h3 id="appearance-nav-title">{{ t('appearance.nav') }}</h3>
        <span class="appearance-status" role="status" aria-live="polite">{{ statusText }}</span>
      </div>

      <ul class="list appearance-nav" aria-labelledby="appearance-nav-title">
        <li v-for="(row, index) in rows" :key="row.key" class="list-row appearance-nav__row"
          :class="{ 'is-hidden': row.hidden }">
          <span class="list-row-lead">
            <DoodleIcon :name="row.key" :tone="row.key === 'settings' ? 'pink' : 'plain'" />
          </span>
          <span class="list-row-main appearance-nav__label">
            {{ row.label }}
            <span v-if="row.pinned" class="tag tag-neutral">{{ t('appearance.pinned') }}</span>
          </span>
          <span class="list-row-trail appearance-nav__actions">
            <button type="button" class="btn btn-ghost btn-sm btn-icon"
              :aria-label="t('appearance.moveUp', { label: row.label })" :disabled="busy || index === 0" @click="move(index, -1)">
              <DoodleIcon name="up" tone="sky" />
            </button>
            <button type="button" class="btn btn-ghost btn-sm btn-icon"
              :aria-label="t('appearance.moveDown', { label: row.label })" :disabled="busy || index === rows.length - 1" @click="move(index, 1)">
              <DoodleIcon name="down" />
            </button>
            <button type="button" class="appearance-switch" role="switch"
              :aria-checked="row.hidden ? 'false' : 'true'" :aria-label="t('appearance.show', { label: row.label })"
              :disabled="busy || row.pinned" @click="toggle(index)">
              <span class="appearance-switch__knob" />
            </button>
          </span>
        </li>
      </ul>

      <div class="appearance-row__foot">
        <button type="button" class="btn btn-ghost btn-sm" :disabled="busy || isDefault" @click="restore">{{ t('appearance.resetNav') }}</button>
      </div>
    </div>
  </section>
</template>

<script setup>
import { t, uiLocale } from '@/i18n/index.js'
import { saveAppearance, savingAppearance, uiTheme } from '@/composables/appearance.js'
import { computed, ref } from 'vue'
import DoodleIcon from '../../components/DoodleIcon.vue'
import { useNavLayout } from '../../composables/useNavLayout.js'
import { NAV_ITEMS } from '../../config/nav-items.js'
import { toNavPref } from '../../config/nav-layout.js'

const THEMES = [
  { value: 'light', label: 'appearance.light' },
  { value: 'dark', label: 'appearance.dark' }
]
const LOCALES = [
  { value: 'zh-CN', label: '简体中文' },
  { value: 'en-US', label: 'English' }
]
const appearanceError = ref('')

async function change(key, value) {
  appearanceError.value = ''
  try {
    await saveAppearance({ [key]: value })
  } catch {
    appearanceError.value = t('appearance.saveError')
  }
}

const nav = useNavLayout()
const rows = nav.rows
const status = ref('idle') // idle | saving | saved | error
const busy = computed(() => status.value === 'saving')

const statusText = computed(() => ({
  idle: '',
  saving: t('appearance.saving'),
  saved: t('appearance.saved'),
  error: t('appearance.saveError')
})[status.value])

const isDefault = computed(() => rows.value.every((row, index) =>
  row.key === NAV_ITEMS[index].key && !row.hidden))

async function commit(pref) {
  status.value = 'saving'
  try {
    await nav.save(pref)
    status.value = 'saved'
  } catch {
    status.value = 'error'
  }
}

function move(index, offset) {
  const next = [...rows.value]
  const target = index + offset
  if (target < 0 || target >= next.length) return
  ;[next[index], next[target]] = [next[target], next[index]]
  void commit(toNavPref(next))
}

function toggle(index) {
  const next = rows.value.map((row, i) => (i === index && !row.pinned ? { ...row, hidden: !row.hidden } : row))
  void commit(toNavPref(next))
}

function restore() {
  status.value = 'saving'
  nav.reset().then(
    () => { status.value = 'saved' },
    () => { status.value = 'error' }
  )
}
</script>

<style scoped>
.appearance-row {
  display: grid;
  gap: var(--anth-space-2);
}

.appearance-error {
  margin: 0;
  color: var(--anth-danger);
}

.appearance-row__head {
  display: flex;
  align-items: baseline;
  justify-content: space-between;
  gap: var(--anth-space-3);
}

.appearance-row__head h3 {
  margin: 0;
  font-size: var(--anth-text-small-size);
  font-weight: var(--anth-weight-medium);
}

.appearance-status {
  color: var(--anth-ink-muted);
  font-size: var(--anth-text-xs);
}

.appearance-nav {
  margin: 0;
  padding: 0;
  list-style: none;
}

.appearance-nav__row {
  min-height: 48px;
  padding-block: 8px;
}

.appearance-nav__row.is-hidden .appearance-nav__label {
  color: var(--anth-ink-muted);
  text-decoration: line-through;
}

.appearance-nav__label {
  display: inline-flex;
  align-items: center;
  gap: var(--anth-space-2);
}

.appearance-nav__actions {
  display: inline-flex;
  align-items: center;
  gap: 4px;
}

.appearance-switch {
  position: relative;
  inline-size: 36px;
  block-size: 20px;
  margin-inline-start: var(--anth-space-2);
  padding: 0;
  border: 1px solid var(--anth-card-border);
  border-radius: var(--anth-radius-pill);
  background: var(--anth-surface-sunken);
  cursor: pointer;
}

.appearance-switch[aria-checked="true"] {
  background: var(--anth-accent);
}

.appearance-switch:disabled {
  cursor: not-allowed;
  opacity: 0.6;
}

.appearance-switch__knob {
  position: absolute;
  inset-block-start: 2px;
  inset-inline-start: 2px;
  inline-size: 14px;
  block-size: 14px;
  border-radius: 50%;
  background: var(--anth-surface-raised);
  transition: transform var(--anth-duration-fast) var(--anth-ease);
}

.appearance-switch[aria-checked="true"] .appearance-switch__knob {
  transform: translateX(16px);
}

.appearance-row__foot {
  display: flex;
  justify-content: flex-end;
}
</style>
