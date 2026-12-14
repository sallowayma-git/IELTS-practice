import { reactive } from 'vue'
import { isTauriRuntime } from '@/api/tauri-bridge.js'
import { lanHides } from '@/utils/lan-mode.js'
import { readPreferenceStrict, setPreferenceDurable } from '@/composables/useTauriPreferences.js'

// frontend-preferences key; value is { status: 'completed' | 'skipped', version }.
export const TOUR_PREF_KEY = 'onboarding-tour'
export const TOUR_VERSION = 1

// One shared state: Settings replays the tour, App mounts the overlay.
export const tour = reactive({ open: false, startAt: 0 })

export function startTour(startAt = 0) {
  if (lanHides('tour')) return
  tour.startAt = startAt
  tour.open = true
}

export async function recordTourResult(status) {
  try {
    await setPreferenceDurable(TOUR_PREF_KEY, { status, version: TOUR_VERSION })
  } catch {
    // A failed write only means the tour may offer itself once more.
  }
}

/** Offer the tour once, on the first run, from the library home only. Automated browsers (e2e) never get it. */
export async function startTourOnFirstRun(router) {
  await router.isReady()
  if (router.currentRoute.value.name !== 'PracticeLibrary') return
  if (!isTauriRuntime() || navigator.webdriver) return
  try {
    const saved = await readPreferenceStrict(TOUR_PREF_KEY, null)
    if (!saved) startTour()
  } catch {
    // Unreadable settings: stay quiet rather than nag on every launch.
  }
}
