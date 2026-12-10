// Pure nav-layout ordering. No Vue or Tauri imports so node:test can load it.
// Preference shape: { order: string[], hidden: string[] }.

export const NAV_LAYOUT_KEY = 'nav-layout'

function keyList(value) {
  return Array.isArray(value) ? value : []
}

/**
 * Every catalog item in the user's order, each annotated with `hidden`.
 * Unknown and duplicate keys are ignored; catalog keys missing from `order`
 * are appended in catalog order; pinned items are never hidden.
 */
export function orderNavItems(catalog, pref) {
  const byKey = new Map(catalog.map((item) => [item.key, item]))
  const hiddenKeys = new Set(keyList(pref?.hidden))
  const keys = []
  const seen = new Set()
  for (const key of [...keyList(pref?.order), ...catalog.map((item) => item.key)]) {
    if (!byKey.has(key) || seen.has(key)) continue
    seen.add(key)
    keys.push(key)
  }
  return keys.map((key) => {
    const item = byKey.get(key)
    return { ...item, hidden: !item.pinned && hiddenKeys.has(key) }
  })
}

/** Visible items only, in display order. */
export function resolveNavLayout(catalog, pref) {
  return orderNavItems(catalog, pref).filter((item) => !item.hidden)
}

/** Normalises rows (from orderNavItems) into the persisted preference shape. */
export function toNavPref(rows) {
  return {
    order: rows.map((row) => row.key),
    hidden: rows.filter((row) => row.hidden && !row.pinned).map((row) => row.key)
  }
}
