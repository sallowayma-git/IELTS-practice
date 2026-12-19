import { onMounted, ref } from 'vue'
import { listSettings, upsertSetting } from '@/api/settings-repository.js'

// Synchronous controls declare just the keys they read. A missing row is a
// completed read, distinct from a stored null and from a failed request.
const missing = Symbol('missing preference')
let cache = new Map()
const pending = new Map()
const controlKeys = new Set()
let allLoaded = false
let needsAll = false

// Bumped whenever the cache is replaced wholesale, so shared readers can re-read.
export const preferencesRevision = ref(0)

/** A fresh, uncached snapshot for one operation, including read-modify-write. */
export async function readPreferenceSnapshot(keys) {
  const current = cache
  const { items } = await listSettings('frontend-preferences', keys)
  if (current !== cache) throw new Error('Preferences changed during the read')
  return new Map(items.map(item => [item.key, item.value]))
}

function cachedValue(key, fallback) {
  return cache.has(key) && cache.get(key) !== missing ? cache.get(key) : fallback
}

function ensureHydrated(keys) {
  if (allLoaded) return
  const needed = keys?.filter(key => !cache.has(key)).sort()
  if (needed?.length === 0) return
  const id = JSON.stringify(needed)
  if (pending.has(id)) return pending.get(id)
  const current = cache
  const request = readPreferenceSnapshot(needed).then(values => {
    if (current !== cache) return
    for (const key of needed ?? values.keys()) {
      // A user edit that finished during the read wins over that snapshot.
      if (!cache.has(key)) cache.set(key, values.has(key) ? values.get(key) : missing)
    }
    if (!needed) allLoaded = true
  }).finally(() => {
    if (pending.get(id) === request) pending.delete(id)
  })
  pending.set(id, request)
  return request
}

/**
 * Read one preference outside a component. A refresh reads SQLite directly.
 * Throws when the settings store cannot be read.
 */
export async function readPreferenceStrict(key, fallback, { refresh = false } = {}) {
  if (refresh) {
    const values = await readPreferenceSnapshot([key])
    return values.has(key) ? values.get(key) : fallback
  }
  await ensureHydrated([key])
  return cachedValue(key, fallback)
}

/** Reload after a native restore updates settings outside this cache. */
export async function reloadTauriPreferences() {
  // Do this before I/O. Even a failed reload must retire old data and reads.
  cache = new Map()
  pending.clear()
  allLoaded = false
  try {
    await ensureHydrated(needsAll ? undefined : [...controlKeys])
  } finally {
    preferencesRevision.value += 1
  }
}

export async function setPreferenceDurable(key, value) {
  const current = cache
  await upsertSetting('frontend-preferences', key, value)
  current.set(key, value)
}

// No argument keeps the legacy full-list API. Pass [] for a write-only user.
export function useTauriPreferences(keys) {
  if (keys) keys.forEach(key => controlKeys.add(key))
  else needsAll = true
  const ready = ref(allLoaded || Boolean(keys?.every(key => cache.has(key))))

  async function hydrateStrict() {
    await ensureHydrated(keys)
  }

  async function hydrate() {
    try {
      await hydrateStrict()
    } catch {
      // Ordinary controls keep their defaults. Data migrations use hydrateStrict.
    }
  }

  onMounted(async () => {
    await hydrate()
    ready.value = true
  })

  function get(key, fallback = '') {
    return cachedValue(key, fallback)
  }

  function set(key, value) {
    const current = cache
    const hadPrevious = current.has(key)
    const previous = current.get(key)
    current.set(key, value)
    void upsertSetting('frontend-preferences', key, value).catch(() => {
      if (current.get(key) !== value) return
      if (hadPrevious) current.set(key, previous)
      else current.delete(key)
    })
  }

  async function setDurable(key, value) {
    return setPreferenceDurable(key, value)
  }

  return { ready, get, set, setDurable, hydrate, hydrateStrict }
}

export default useTauriPreferences
