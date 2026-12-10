import { computed, shallowRef, watch } from 'vue'
import { preferencesRevision, useTauriPreferences } from './useTauriPreferences.js'
import { NAV_ITEMS } from '../config/nav-items.js'
import { NAV_LAYOUT_KEY, orderNavItems, resolveNavLayout, toNavPref } from '../config/nav-layout.js'

export { resolveNavLayout, orderNavItems, toNavPref, NAV_LAYOUT_KEY }

// Shared across every mounted user so NavBar follows edits made in 设置.
const layoutPref = shallowRef(null)

export function useNavLayout() {
  const preferences = useTauriPreferences()

  watch(
    () => [preferences.ready.value, preferencesRevision.value],
    ([ready]) => {
      if (ready) layoutPref.value = preferences.get(NAV_LAYOUT_KEY, null)
    },
    { immediate: true }
  )

  const rows = computed(() => orderNavItems(NAV_ITEMS, layoutPref.value))
  const items = computed(() => rows.value.filter((item) => !item.hidden))

  /** Persist a preference. Updates the shared state first so rapid clicks never lose edits. */
  async function save(pref) {
    const next = toNavPref(orderNavItems(NAV_ITEMS, pref))
    const previous = layoutPref.value
    layoutPref.value = next
    try {
      await preferences.setDurable(NAV_LAYOUT_KEY, next)
    } catch (error) {
      layoutPref.value = previous
      throw error
    }
  }

  function reset() {
    return save({ order: [], hidden: [] })
  }

  return { rows, items, save, reset }
}

export default useNavLayout
