<template>
  <section id="settings-appearance" data-tour="settings-appearance" class="card settings-card" aria-labelledby="settings-appearance-title">
    <div class="settings-card__head">
      <h2 id="settings-appearance-title">{{ t('appearance.section') }}</h2>
      <p class="field-help">{{ t('appearance.navHelp') }}</p>
    </div>

    <div class="appearance-layout">
      <div class="appearance-row">
        <div class="appearance-row__head">
          <h3 id="appearance-nav-title">{{ t('appearance.nav') }}</h3>
          <span class="appearance-status" role="status" aria-live="polite">{{ statusText }}</span>
        </div>

        <ul ref="navList" class="list appearance-nav" aria-labelledby="appearance-nav-title">
          <li v-for="(row, index) in rows" :key="row.key" class="list-row appearance-nav__row" :data-nav-key="row.key"
            :class="{ 'is-hidden': row.hidden }">
            <span class="list-row-lead">
              <DoodleIcon :name="row.key" :tone="row.key === 'settings' ? 'pink' : 'plain'" />
            </span>
            <span class="list-row-main appearance-nav__label">
              <span class="appearance-nav__name">{{ row.label }}</span>
              <span v-if="row.pinned" class="tag tag-neutral">{{ t('appearance.pinned') }}</span>
            </span>
            <span class="list-row-trail appearance-nav__actions">
              <button type="button" class="btn btn-ghost btn-sm btn-icon" data-nav-move="-1"
                :aria-label="t('appearance.moveUp', { label: row.label })" :disabled="busy || index === 0" @click="move(index, -1)">
                <DoodleIcon name="up" tone="sky" />
              </button>
              <button type="button" class="btn btn-ghost btn-sm btn-icon" data-nav-move="1"
                :aria-label="t('appearance.moveDown', { label: row.label })" :disabled="busy || index === rows.length - 1" @click="move(index, 1)">
                <DoodleIcon name="down" />
              </button>
              <SettingSwitch class="appearance-nav__switch" :model-value="!row.hidden" :aria-label="t('appearance.show', { label: row.label })"
                :disabled="busy || row.pinned" @update:model-value="toggle(index)" />
            </span>
          </li>
        </ul>

        <div class="appearance-row__foot">
          <button type="button" class="btn btn-ghost btn-sm" :disabled="busy || isDefault" @click="restore">{{ t('appearance.resetNav') }}</button>
        </div>
      </div>

      <div class="appearance-options">
        <div class="setting-row">
          <div class="setting-row__copy">
            <strong id="appearance-language-label">{{ t('appearance.language') }}</strong>
          </div>
          <div class="setting-row__control">
            <div class="segmented" role="group" aria-labelledby="appearance-language-label">
              <button v-for="option in LOCALES" :key="option.value" type="button" class="segmented-item"
                :lang="option.value" :aria-pressed="uiLocale === option.value ? 'true' : 'false'"
                :data-appearance-locale="option.value" @click="change('locale', option.value)">
                {{ option.label }}
              </button>
            </div>
          </div>
        </div>

        <div class="setting-row">
          <div class="setting-row__copy">
            <strong id="appearance-theme-label">{{ t('appearance.theme') }}</strong>
          </div>
          <div class="setting-row__control">
            <div class="segmented appearance-themes" role="group" aria-labelledby="appearance-theme-label">
              <button v-for="option in THEMES" :key="option.value" type="button" class="segmented-item"
                :aria-pressed="uiTheme === option.value ? 'true' : 'false'" :data-appearance-theme="option.value"
                @click="change('theme', option.value)">
                {{ t(option.label) }}
              </button>
            </div>
          </div>
        </div>

        <p v-if="appearanceError" class="field-help appearance-error" role="alert">{{ appearanceError }}</p>
      </div>
    </div>
  </section>
</template>

<script setup>
import { t, uiLocale } from '@/i18n/index.js'
import { saveAppearance, savingAppearance, uiTheme, UI_THEMES } from '@/composables/appearance.js'
import { computed, nextTick, onBeforeUnmount, ref } from 'vue'
import DoodleIcon from '../../components/DoodleIcon.vue'
import SettingSwitch from './SettingSwitch.vue'
import { useNavLayout } from '../../composables/useNavLayout.js'
import { NAV_ITEMS } from '../../config/nav-items.js'
import { toNavPref } from '../../config/nav-layout.js'

const THEMES = UI_THEMES.map(value => ({ value, label: `appearance.${value}` }))
const LOCALES = [
  { value: 'zh-CN', label: '简体中文' },
  { value: 'en-US', label: 'English' }
]
const appearanceError = ref('')

// Saves are queued; a click during one is ignored instead of disabling the control and dropping focus.
async function change(key, value) {
  if (savingAppearance.value) return
  appearanceError.value = ''
  try {
    await saveAppearance({ [key]: value })
  } catch {
    appearanceError.value = t('appearance.saveError')
  }
}

const nav = useNavLayout()
const rows = nav.rows
const isDefault = computed(() => rows.value.every((row, index) =>
  row.key === NAV_ITEMS[index].key && !row.hidden))
const status = ref('idle') // idle | saving | saved | error
const busy = computed(() => status.value === 'saving')

const statusText = computed(() => ({
  idle: '',
  saving: t('appearance.saving'),
  saved: t('appearance.saved'),
  error: t('appearance.saveError')
})[status.value])

// "Saved" is a confirmation, not a state: it fades back to idle.
let idleTimer = 0
function setStatus(next) {
  clearTimeout(idleTimer)
  status.value = next
  if (next === 'saved') idleTimer = setTimeout(() => { status.value = 'idle' }, 2000)
}
onBeforeUnmount(() => clearTimeout(idleTimer))

async function commit(pref) {
  setStatus('saving')
  try {
    await nav.save(pref)
    setStatus('saved')
  } catch {
    setStatus('error')
  }
}

const navList = ref(null)

// Saving disables the buttons and the list re-orders, so focus is put back by item key:
// the same button, or its opposite when the pressed one hit an edge and became disabled.
function refocusMove(key, offset) {
  const row = navList.value?.querySelector(`[data-nav-key="${key}"]`)
  const buttons = [offset, -offset].map((dir) => row?.querySelector(`[data-nav-move="${dir}"]`))
  buttons.find((button) => button && !button.disabled)?.focus()
}

async function move(index, offset) {
  const next = [...rows.value]
  const target = index + offset
  if (target < 0 || target >= next.length) return
  const key = next[index].key
  ;[next[index], next[target]] = [next[target], next[index]]
  await commit(toNavPref(next))
  await nextTick()
  refocusMove(key, offset)
}

function toggle(index) {
  const next = rows.value.map((row, i) => (i === index && !row.pinned ? { ...row, hidden: !row.hidden } : row))
  void commit(toNavPref(next))
}

function restore() {
  setStatus('saving')
  nav.reset().then(() => setStatus('saved'), () => setStatus('error'))
}
</script>

<style scoped>
#settings-appearance {
  container-type: inline-size;
}

.appearance-layout {
  display: grid;
  grid-template-columns: minmax(0, 360px) minmax(0, 220px);
  align-items: start;
  gap: var(--anth-space-6);
}

.appearance-row {
  display: grid;
  gap: var(--anth-space-2);
  max-inline-size: 360px;
}

.appearance-options .setting-row {
  display: grid;
  justify-content: start;
  gap: var(--anth-space-2);
}

.appearance-themes .segmented-item {
  padding-inline: clamp(5px, 1.5cqi, 10px);
  gap: 4px;
}

.appearance-options .setting-row:first-child {
  padding-block-start: 0;
}

@container (max-width: 560px) {
  .appearance-layout {
    grid-template-columns: minmax(0, 1fr);
    gap: var(--anth-space-4);
  }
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

/* Five rows at a time; the rest scroll. Moving a row keeps its button focused, and so in view. */
.appearance-nav {
  max-height: calc(48px * 5);
  overflow-y: auto;
  /* Scrollbars are hidden app-wide; exactly five rows would hide that there are more. */
  scrollbar-width: thin;
  scrollbar-color: var(--anth-scrollbar-thumb) transparent;
  overscroll-behavior: contain;
  inline-size: 100%;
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

.appearance-nav__label.list-row-main {
  display: inline-flex;
  flex-direction: row;
  align-items: center;
  gap: var(--anth-space-2);
  min-width: 0;
  white-space: nowrap;
}

.appearance-nav__name {
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.appearance-nav__label .tag {
  flex: none;
  white-space: nowrap;
}

.appearance-nav__actions {
  display: inline-flex;
  align-items: center;
  gap: 4px;
}

.appearance-nav__switch {
  margin-inline-start: var(--anth-space-2);
}

.appearance-row__foot {
  display: flex;
  justify-content: flex-end;
}
</style>
