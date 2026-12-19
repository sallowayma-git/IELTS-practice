import { listSettings, upsertSetting } from '@/api/settings-repository.js'
import { detachReadingShelfRecord, removeReadingShelfOccurrence } from './readingVocabShelf.js'

export const READING_OCCURRENCES_KEY = 'reading-vocabulary-occurrences'
let tail = Promise.resolve()

export function readingVocabSourceKey(activity, assetId) {
  return JSON.stringify([activity, assetId])
}

export async function readReadingVocabSources() {
  const { items } = await listSettings('frontend-preferences', [READING_OCCURRENCES_KEY])
  const entry = items.find(item => item.key === READING_OCCURRENCES_KEY)
  if (!entry) return {}
  // A stored value we cannot read is a failed read: writing a merged blob back would wipe it.
  if (entry.value && typeof entry.value === 'object' && !Array.isArray(entry.value)) return entry.value
  throw new Error('Reading vocabulary sources are unreadable; refusing to overwrite them.')
}

export async function listReadingVocabOccurrences(activity, assetId) {
  if (!assetId) return []
  const sources = await readReadingVocabSources()
  return sources[readingVocabSourceKey(activity, assetId)]?.occurrences || []
}

export function readingVocabSourceItemIds(source) {
  const excluded = new Set(source?.excluded || [])
  return new Set([
    ...(source?.manual || []), ...(source?.occurrences || []).map(row => row.itemId)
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
      shelfRemoved: false,
      excluded: (current.excluded || []).filter(id => id !== itemId),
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
    return { ...removeReadingShelfOccurrence(current, record), removed: { [record.id]: token } }
  })
  return { rows: next.occurrences, token }
}

export async function restoreReadingVocabOccurrence(activity, assetId, record, token) {
  const next = await mutate(activity, assetId, current => {
    if (current.removed?.[record.id] !== token) throw new Error('This removal can no longer be undone')
    const removed = { ...current.removed }
    delete removed[record.id]
    return { ...current, occurrences: [...current.occurrences, record], removed }
  })
  return next.occurrences
}

export async function addReadingVocabSourceWord(assetId, sourceTitle, itemId) {
  return addReadingVocabSourceWords(assetId, sourceTitle, [itemId])
}

export async function addReadingVocabSourceWords(assetId, sourceTitle, itemIds) {
  const added = new Set(itemIds)
  await mutate('reading', assetId, current => {
    const manual = current.manual || []
    const excluded = current.excluded || []
    if ([...added].every(id => manual.includes(id)) && !excluded.some(id => added.has(id))) return current
    return {
      ...current,
      sourceTitle: sourceTitle || current.sourceTitle,
      manual: [...new Set([...manual, ...added])],
      excluded: excluded.filter(id => !added.has(id))
    }
  })
}

export async function removeReadingVocabSourceWords(assetId, itemIds) {
  await mutate('reading', assetId, source => detachReadingShelfRecord(source, itemIds, false))
}

export async function removeReadingVocabShelfArticle(assetId, itemIds) {
  await mutate('reading', assetId, source => detachReadingShelfRecord(source, itemIds, true))
}

export async function rememberReadingVocabSource(assetId, sourceTitle) {
  await mutate('reading', assetId, current => ({
    ...current, sourceTitle: sourceTitle || current.sourceTitle,
    shelfRemoved: false,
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
