import { computed, readonly, ref } from 'vue'
import { readPreferenceStrict, reloadTauriPreferences, setPreferenceDurable } from '@/composables/useTauriPreferences.js'
import { applyUiLocale, UI_LOCALES } from '@/i18n/index.js'

const KEY = 'ui-appearance'
export const UI_THEMES = ['light', 'dark', 'nina']
const theme = ref('light')
const pendingSaves = ref(0)
let preferenceQueue = Promise.resolve()
export const uiTheme = readonly(theme)
export const savingAppearance = computed(() => pendingSaves.value > 0)

function queuePreferenceUpdate(update) {
  const result = preferenceQueue.then(update)
  preferenceQueue = result.catch(() => {})
  return result
}

function normalize(value) {
  return {
    theme: UI_THEMES.includes(value?.theme) ? value.theme : 'light',
    locale: UI_LOCALES.includes(value?.locale) ? value.locale : UI_LOCALES[0]
  }
}

function apply(value) {
  theme.value = value.theme
  applyUiLocale(value.locale)
  if (typeof document !== 'undefined') document.documentElement.dataset.atlasTheme = value.theme
}

export function initializeAppearance() {
  return queuePreferenceUpdate(async () => {
    const saved = await readPreferenceStrict(KEY, null, { refresh: true }).catch(() => null)
    apply(normalize(saved))
  })
}

export function restoreAppearancePreferences(restore, onRestored) {
  return queuePreferenceUpdate(async () => {
    const report = await restore()
    // The import already replaced the data; a failed preference reload must not hide that from the caller.
    try {
      await reloadTauriPreferences()
      apply(normalize(await readPreferenceStrict(KEY, null)))
    } finally {
      await onRestored?.(report)
    }
    return report
  })
}

export async function saveAppearance(patch) {
  pendingSaves.value += 1
  try {
    await queuePreferenceUpdate(async () => {
      // Startup can display defaults while the stored preferences are temporarily unreadable.
      const saved = await readPreferenceStrict(KEY, null, { refresh: true })
      const next = normalize({ ...saved, ...patch })
      await setPreferenceDurable(KEY, next)
      apply(next)
    })
  } finally {
    pendingSaves.value -= 1
  }
}
