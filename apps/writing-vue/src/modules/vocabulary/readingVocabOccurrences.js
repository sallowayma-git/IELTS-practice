import { listSettings, upsertSetting } from '@/api/settings-repository.js'

export const READING_OCCURRENCES_KEY = 'reading-vocabulary-occurrences'
const IMPORT_KEY = JSON.stringify(['legacy-backup', 'v1'])
let tail = Promise.resolve()

export function readingVocabSourceKey(activity, assetId) {
  return JSON.stringify([activity, assetId])
}

export async function readReadingVocabSources() {
  const { items } = await listSettings('frontend-preferences')
  const value = items.find(item => item.key === READING_OCCURRENCES_KEY)?.value
  return value && typeof value === 'object' && !Array.isArray(value) ? value : {}
}

export async function listReadingVocabOccurrences(activity, assetId) {
  if (!assetId) return []
  const sources = await readReadingVocabSources()
  return sources[readingVocabSourceKey(activity, assetId)]?.occurrences || []
}

export function readingVocabSourceItemIds(source) {
  const removed = new Set(source?.legacyRemoved || [])
  const excluded = new Set(source?.excluded || [])
  const pending = (source?.legacyPending || []).filter(row => !removed.has(row.anchor.id))
  return new Set([
    ...(source?.manual || []), ...(source?.legacyManual || []), ...pending.map(row => row.itemId),
    ...(source?.occurrences || []).map(row => row.itemId)
  ].filter(id => !excluded.has(id)))
}

export function formatReadingVocabTxt(items) {
  const words = new Map()
  for (const item of items) {
    if (typeof item?.term !== 'string') continue
    const word = item.term.replace(/\s+/g, ' ').trim()
    const normalized = item.term.trim().toLowerCase()
    if (word && !words.has(normalized)) words.set(normalized, word)
  }
  return [...words.keys()].sort().map(key => words.get(key)).join('\n')
}

function mutateSources(update) {
  const task = tail.then(async () => {
    const sources = await readReadingVocabSources()
    const next = update(sources)
    if (next !== sources) await upsertSetting('frontend-preferences', READING_OCCURRENCES_KEY, next)
    return next
  })
  tail = task.catch(() => undefined)
  return task
}

async function mutate(activity, assetId, update) {
  const key = readingVocabSourceKey(activity, assetId)
  const sources = await mutateSources(current => {
    const source = current[key] || { occurrences: [], removed: {} }
    const next = update(source)
    return next === source ? current : { ...current, [key]: next }
  })
  return sources[key] || { occurrences: [], removed: {} }
}

export function getReadingVocabImport(sources) {
  return sources[IMPORT_KEY] || null
}

export async function saveReadingVocabImport(backup, projection) {
  return mutateSources(sources => {
    const next = { ...sources, [IMPORT_KEY]: backup }
    const byAsset = new Map(projection.articles.map(article => [article.assetId, {
      sourceTitle: article.sourceTitle, legacyVisit: article.visit || null, legacyManual: [], legacyPending: []
    }]))
    for (const { article, itemId } of projection.manual) byAsset.get(article.assetId).legacyManual.push(itemId)
    for (const { article, itemId, anchor } of projection.occurrences) byAsset.get(article.assetId).legacyPending.push({ itemId, anchor })
    for (const [key, source] of Object.entries(sources)) {
      if (!source.legacyManual) continue
      const [activity, assetId] = JSON.parse(key)
      if (activity === 'reading' && !byAsset.has(assetId)) {
        next[key] = { ...source, legacyManual: [], legacyPending: [], legacyVisit: null,
          occurrences: source.occurrences.filter(row => !row.legacyId) }
      }
    }
    for (const [assetId, incoming] of byAsset) {
      const key = readingVocabSourceKey('reading', assetId)
      const source = sources[key] || { occurrences: [], removed: {} }
      const excluded = new Set(source.excluded || [])
      const removed = new Set(source.legacyRemoved || [])
      const legacyPending = incoming.legacyPending.filter(row => !excluded.has(row.itemId) && !removed.has(row.anchor.id))
      const retained = new Set(legacyPending.map(row => row.anchor.id))
      next[key] = { ...source, ...incoming, sourceTitle: source.sourceTitle || incoming.sourceTitle,
        legacyManual: [...new Set(incoming.legacyManual)].filter(id => !excluded.has(id)), legacyPending,
        occurrences: source.occurrences.filter(row => !row.legacyId || retained.has(row.legacyId)) }
    }
    return next
  })
}

export async function resolveReadingVocabImportAnchors(assetId, resolveAnchor) {
  const next = await mutate('reading', assetId, current => {
    const seen = new Set(current.occurrences.map(row => row.legacyId).filter(Boolean))
    const excluded = new Set(current.excluded || [])
    const removed = new Set(current.legacyRemoved || [])
    const occurrences = current.occurrences.slice()
    const legacyFound = { ...current.legacyFound }
    let changed = false
    for (const { itemId, anchor } of current.legacyPending || []) {
      if (seen.has(anchor.id) || excluded.has(itemId) || removed.has(anchor.id)) continue
      const selection = resolveAnchor(anchor)
      if (!selection) continue
      const id = occurrenceId(itemId, selection)
      if (legacyFound[anchor.id] !== id) {
        legacyFound[anchor.id] = id
        changed = true
      }
      if (occurrences.some(row => row.id === id)) continue
      occurrences.push({ ...selection, id, itemId, legacyId: anchor.id, createdAt: anchor.createdAt })
      changed = true
    }
    return changed ? { ...current, occurrences, legacyFound } : current
  })
  return next.occurrences
}

function occurrenceId(itemId, selection) {
  return JSON.stringify([itemId, selection.scope, selection.startOffset, selection.endOffset, selection.quote])
}

export async function saveReadingVocabOccurrence(activity, assetId, selection, itemId) {
  const id = occurrenceId(itemId, selection)
  const next = await mutate(activity, assetId, current => {
    if (current.occurrences.some(row => row.id === id)) return current
    const removed = { ...current.removed }
    delete removed[id]
    const row = { ...selection, itemId, id, createdAt: new Date().toISOString() }
    return {
      ...current,
      sourceTitle: selection.sourceTitle || current.sourceTitle,
      lastVisitedAt: row.createdAt,
      occurrences: [...current.occurrences, row],
      removed
    }
  })
  return next.occurrences
}

export async function removeReadingVocabOccurrence(activity, assetId, record) {
  const token = crypto.randomUUID()
  const next = await mutate(activity, assetId, current => {
    if (!current.occurrences.some(row => row.id === record.id && row.createdAt === record.createdAt)) {
      throw new Error('This reading occurrence has changed')
    }
    const legacyIds = Object.entries(current.legacyFound || {}).filter(([, id]) => id === record.id).map(([id]) => id)
    return {
      ...current,
      occurrences: current.occurrences.filter(row => row.id !== record.id),
      removed: { [record.id]: token },
      ...(legacyIds.length ? { legacyRemoved: [...new Set([...(current.legacyRemoved || []), ...legacyIds])] } : {})
    }
  })
  return { rows: next.occurrences, token }
}

export async function restoreReadingVocabOccurrence(activity, assetId, record, token) {
  const next = await mutate(activity, assetId, current => {
    if (current.removed?.[record.id] !== token) throw new Error('This removal can no longer be undone')
    const removed = { ...current.removed }
    delete removed[record.id]
    const legacyRemoved = (current.legacyRemoved || []).filter(id => current.legacyFound?.[id] !== record.id)
    return { ...current, occurrences: [...current.occurrences, record], removed,
      ...(legacyRemoved.length !== current.legacyRemoved?.length ? { legacyRemoved } : {}) }
  })
  return next.occurrences
}

export async function addReadingVocabSourceWord(assetId, sourceTitle, itemId) {
  await mutate('reading', assetId, current => {
    const manual = current.manual || []
    if (manual.includes(itemId)) return current
    return {
      ...current,
      sourceTitle: sourceTitle || current.sourceTitle,
      manual: [...manual, itemId],
      excluded: (current.excluded || []).filter(id => id !== itemId)
    }
  })
}

export async function removeReadingVocabSourceWords(assetId, itemIds) {
  const ids = new Set(itemIds)
  await mutate('reading', assetId, current => ({
    ...current,
    occurrences: current.occurrences.filter(row => !ids.has(row.itemId)),
    manual: (current.manual || []).filter(itemId => !ids.has(itemId)),
    legacyManual: (current.legacyManual || []).filter(itemId => !ids.has(itemId)),
    legacyPending: (current.legacyPending || []).filter(row => !ids.has(row.itemId)),
    excluded: [...new Set([...(current.excluded || []), ...ids])],
    // A previous in-reader undo must not restore a source relationship that
    // was explicitly removed from the vocabulary library.
    removed: {}
  }))
}

export async function rememberReadingVocabSource(assetId, sourceTitle) {
  await mutate('reading', assetId, current => ({
    ...current, sourceTitle: sourceTitle || current.sourceTitle,
    lastVisitedAt: new Date().toISOString()
  }))
}

export function findReadingVocabRange(text, record) {
  const { quote, startOffset, endOffset, before = '', after = '' } = record
  if (typeof quote !== 'string' || !quote || typeof before !== 'string' || typeof after !== 'string') return null
  const matches = start => text.slice(start, start + quote.length) === quote
    && text.slice(Math.max(0, start - before.length), start) === before
    && text.slice(start + quote.length, start + quote.length + after.length) === after
  if (Number.isInteger(startOffset) && startOffset >= 0 && endOffset - startOffset === quote.length && matches(startOffset)) return [startOffset, endOffset]
  let unique = -1
  for (let start = text.indexOf(quote); start !== -1; start = text.indexOf(quote, start + quote.length)) {
    if (!matches(start)) continue
    if (unique !== -1) return null
    unique = start
  }
  return unique === -1 ? null : [unique, unique + quote.length]
}
