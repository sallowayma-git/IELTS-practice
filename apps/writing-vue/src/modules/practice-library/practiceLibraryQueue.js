const storagePrefix = 'atlas.practice-library.queue.'
const maxQueues = 8

export function practiceLibraryQueueQuery(query = {}) {
  const { practiceQueue, practiceQueueCard } = query
  return typeof practiceQueue === 'string' && practiceQueue && typeof practiceQueueCard === 'string' && practiceQueueCard
    ? { practiceQueue, practiceQueueCard }
    : {}
}

function activityPrefix(activity) {
  return `${storagePrefix}${activity}.`
}

function saveQueue(activity, token, entries) {
  sessionStorage.setItem(activityPrefix(activity) + token, JSON.stringify(entries))
}

export function beginPracticeLibraryQueue(activity, orderedEntries, currentCardId, openedAssetId) {
  if (!openedAssetId) return {}
  const entries = [...new Map(orderedEntries.map(entry => [entry.id, { ...entry }])).values()]
  const currentIndex = entries.findIndex(entry => entry.id === currentCardId)
  if (currentIndex < 0 || currentIndex === entries.length - 1) return {}
  entries[currentIndex].assetId = openedAssetId
  try {
    const token = crypto.randomUUID()
    const keys = Object.keys(sessionStorage).filter(key => key.startsWith(activityPrefix(activity)))
    for (const key of keys.slice(0, Math.max(0, keys.length - maxQueues + 1))) sessionStorage.removeItem(key)
    saveQueue(activity, token, entries)
    return { practiceQueue: token, practiceQueueCard: currentCardId }
  } catch {
    return {}
  }
}

function readQueue(activity, token) {
  if (!token) return []
  try {
    const entries = JSON.parse(sessionStorage.getItem(activityPrefix(activity) + token))
    return Array.isArray(entries) ? entries : []
  } catch {
    return []
  }
}

export function nextPracticeLibraryEntry(activity, query, currentAssetId, include = () => true) {
  if (!currentAssetId) return null
  const { practiceQueue, practiceQueueCard } = practiceLibraryQueueQuery(query)
  const entries = readQueue(activity, practiceQueue)
  const currentIndex = entries.findIndex(entry => entry?.id === practiceQueueCard && entry.assetId === currentAssetId)
  return currentIndex < 0 ? null : entries.slice(currentIndex + 1).find(include) || null
}

export function advancePracticeLibraryQueue(activity, query, entry, openedAssetId) {
  const { practiceQueue } = practiceLibraryQueueQuery(query)
  const entries = readQueue(activity, practiceQueue)
  const current = entries.find(item => item?.id === entry?.id)
  if (!current || !openedAssetId) return {}
  current.assetId = openedAssetId
  try {
    saveQueue(activity, practiceQueue, entries)
    return { practiceQueue, practiceQueueCard: current.id }
  } catch {
    return {}
  }
}

export function formatLibraryPracticeDuration(milliseconds) {
  if (typeof milliseconds !== 'number' || !Number.isFinite(milliseconds) || milliseconds < 0) return '—'
  const seconds = Math.round(milliseconds / 1000)
  return `${Math.floor(seconds / 60)}:${String(seconds % 60).padStart(2, '0')}`
}
