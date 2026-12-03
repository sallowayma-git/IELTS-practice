import { vocabularyKey } from './vocabFileIO.js'

const TABLES = ['sources', 'articles', 'terms', 'associations', 'occurrences', 'visits']
const FENCES = ['articles', 'visits', 'terms', 'canonicalTerms', 'associations', 'occurrences']

function backupEnvelopes(value) {
  if (value?.data?.format === 'ielts-atlas-data-v2') return value.data.envelopes
  return value?.envelopes
}

function readDocument(value) {
  const envelope = backupEnvelopes(value)?.['vocab.readingState']
  if (envelope?.state === 'cleared') return { generation: 'initial', reading: {}, tombstones: {} }
  const document = envelope?.data ?? value
  if (document?.schemaVersion !== 1 || !document.reading || typeof document.reading !== 'object'
    || Array.isArray(document.reading) || typeof document.generation !== 'string') {
    throw new TypeError('Unsupported reading vocabulary backup')
  }
  for (const table of TABLES) {
    const rows = document.reading[table]
    if (rows === undefined) continue
    if (!Array.isArray(rows) || rows.some(row => !row || typeof row.id !== 'string' || !row.id.startsWith('['))
      || new Set(rows.map(row => row.id)).size !== rows.length) throw new TypeError(`Invalid reading vocabulary table ${table}`)
  }
  return document
}

function clock(stamp) {
  return typeof stamp?.at === 'string' ? Date.parse(stamp.at) : NaN
}

function newestStamp(left, right) {
  const leftAt = clock(left)
  const rightAt = clock(right)
  if (!Number.isFinite(leftAt)) return Number.isFinite(rightAt) ? right : null
  return rightAt > leftAt ? right : left
}

function isDeleted(stamp, at) {
  return clock(stamp) >= Date.parse(at)
}

function applyTombstones(reading, tombstones) {
  const deletedTerms = new Set()
  const terms = (reading.terms || []).filter(term => {
    if (!isDeleted(tombstones.canonicalTerms[term.id], term.createdAt)) return true
    deletedTerms.add(term.id)
    return false
  })
  const associations = (reading.associations || []).filter(row => !deletedTerms.has(row.termId) && ![
    tombstones.all, tombstones.articles[row.articleId], tombstones.terms[row.termId], tombstones.associations[row.id]
  ].some(stamp => isDeleted(stamp, row.updatedAt)))
  const associationIds = new Set(associations.map(row => row.id))
  const occurrences = (reading.occurrences || []).filter(row => associationIds.has(row.associationId)
    && !isDeleted(tombstones.occurrences[row.id], row.updatedAt))
  const anchored = new Set(occurrences.map(row => row.associationId))
  const visits = (reading.visits || []).filter(row => !isDeleted(tombstones.visits[row.articleId], row.lastVisitedAt))
  return { ...reading, terms, associations: associations.filter(row => row.manual || anchored.has(row.id)), occurrences, visits }
}

function stableJson(value) {
  if (Array.isArray(value)) return `[${value.map(stableJson).join(',')}]`
  if (value && typeof value === 'object') {
    return `{${Object.keys(value).sort().map(key => `${JSON.stringify(key)}:${stableJson(value[key])}`).join(',')}}`
  }
  return JSON.stringify(value) || ''
}

function mergeMetadata(local, row, clockField) {
  const localAt = local[clockField] || ''
  const incomingAt = row[clockField] || ''
  const merged = { ...local }
  for (const [key, value] of Object.entries(row)) {
    if (!Object.hasOwn(local, key) || incomingAt > localAt
      || (incomingAt === localAt && stableJson(value) > stableJson(local[key]))) {
      Object.defineProperty(merged, key, { value, enumerable: true, writable: true, configurable: true })
    }
  }
  return merged
}

function mergeRows(table, existing, incoming) {
  const rows = new Map((existing || []).map(row => [row.id, row]))
  for (const row of incoming || []) {
    const local = rows.get(row.id)
    if (!local) {
      rows.set(row.id, row)
      continue
    }
    const merged = mergeMetadata(local, row, table === 'visits' ? 'lastVisitedAt' : 'updatedAt')
    if (row.createdAt && local.createdAt) merged.createdAt = [local.createdAt, row.createdAt].sort()[0]
    if (table === 'visits') merged.firstVisitedAt = [local.firstVisitedAt, row.firstVisitedAt].sort()[0]
    if (table === 'terms') merged.wordRef = local.wordRef
    if (table === 'associations') merged.manual = local.manual || row.manual
    if (table === 'articles') {
      const titleFields = ['title', 'titleUpdatedAt']
      const localTitle = Object.fromEntries(titleFields.filter(key => Object.hasOwn(local, key)).map(key => [key, local[key]]))
      const incomingTitle = Object.fromEntries(titleFields.filter(key => Object.hasOwn(row, key)).map(key => [key, row[key]]))
      Object.assign(merged, mergeMetadata(localTitle, incomingTitle, 'titleUpdatedAt'))
      if (row.contentRefs || local.contentRefs) {
        merged.contentRefs = [...new Set([...(row.contentRefs || []), ...(local.contentRefs || [])])].sort()
      }
    }
    rows.set(row.id, merged)
  }
  return [...rows.values()].sort((left, right) => {
    if (left.id === right.id) return 0
    return left.id < right.id ? -1 : 1
  })
}

// The source application carries reading provenance independently of its vocabulary
// owner documents. Preserve its IDs through repeated wire merges and leave owner data
// (including per-list schedules) to the importer.
export function mergeReadingVocabBackup(localDocument, backup) {
  const local = localDocument ? readDocument(localDocument) : { generation: 'initial', reading: {}, tombstones: {} }
  const incoming = readDocument(backup)
  const localFences = local.tombstones || {}
  const incomingFences = incoming.tombstones || {}
  const tombstones = Object.fromEntries(FENCES.map(table => {
    const left = localFences[table] || {}
    const right = incomingFences[table] || {}
    const ids = new Set([...Object.keys(left), ...Object.keys(right)])
    const entries = [...ids].map(id => [id, newestStamp(left[id], right[id])]).filter(([, stamp]) => stamp)
    return [table, Object.fromEntries(entries)]
  }))
  tombstones.all = newestStamp(localFences.all, incomingFences.all) || null

  // Filtering both inputs prevents an old createdAt from concealing a recollection.
  const left = applyTombstones(local.reading, tombstones)
  const right = applyTombstones(incoming.reading, tombstones)
  const reading = Object.fromEntries(TABLES.map(table => [table, mergeRows(table, left[table], right[table])]))
  return { schemaVersion: 1, generation: local.generation, reading: applyTombstones(reading, tombstones), tombstones }
}

// Exact binding and anchor translation require the target content. When a resolver
// has no match, keep the legacy record in its original document for a future import.
export function resolveReadingVocabBackup(document, { resolveAsset, resolveItemId, resolveAnchor }) {
  const { reading } = mergeReadingVocabBackup(null, document)
  const sources = new Map(reading.sources.map(source => [source.id, source]))
  const terms = new Map(reading.terms.map(term => [term.id, term]))
  const visits = new Map(reading.visits.map(visit => [visit.articleId, visit]))
  const articles = new Map()
  const ignoredAssets = new Set()
  const legacyArticles = new Map()
  for (const article of reading.articles) {
    const source = sources.get(article.sourceId)
    const assetId = source && resolveAsset(source, article)
    if (!assetId || ignoredAssets.has(assetId)) continue
    if (legacyArticles.has(assetId)) {
      articles.delete(legacyArticles.get(assetId))
      ignoredAssets.add(assetId)
      continue
    }
    legacyArticles.set(assetId, article.id)
    articles.set(article.id, { assetId, sourceTitle: article.title, visit: visits.get(article.id) })
  }
  const associations = new Map()
  for (const row of reading.associations) {
    const article = articles.get(row.articleId)
    const term = terms.get(row.termId)
    const itemId = article && term && resolveItemId(term.wordRef, term.normalizedTerm)
    if (article && itemId) associations.set(row.id, { article, itemId, manual: row.manual, updatedAt: row.updatedAt })
  }
  const occurrences = []
  for (const row of reading.occurrences) {
    const relation = associations.get(row.associationId)
    if (!relation || !resolveAnchor) continue
    const anchor = resolveAnchor(relation.article.assetId, row)
    if (anchor) occurrences.push({ ...relation, anchor, legacyId: row.id, createdAt: row.createdAt })
  }
  return {
    articles: [...articles.values()], manual: [...associations.values()].filter(row => row.manual), occurrences,
    missingArticles: reading.articles.length - articles.size,
    missingAssociations: reading.associations.length - associations.size,
    missingOccurrences: reading.occurrences.length - occurrences.length
  }
}

export function findReadingVocabBackupAsset(assets, source, article) {
  if ((article.contentRefs || []).length > 1) return null
  const direct = assets.get(article.examId)
  if (!direct || direct.pdfOnly) return null
  if (direct?.sourceKind === 'builtin' && source.kind === 'builtin' && source.libraryId === 'default') return direct.id
  if (/^(jiufen-native-|idictation-reading-|idictation-reader-)/u.test(direct.id)) return direct.id
  if (source.kind === 'imported' && direct.sourceKind === 'imported' && direct.contentRef && article.contentRefs?.includes(direct.contentRef)) return direct.id
  return null
}

export function readingVocabBackupOwnerHints(previous, backup, reading) {
  const documents = backupEnvelopes(backup) || {}
  const wordsByList = new Map(Object.entries(documents['vocab.lists']?.data || {}))
  wordsByList.set('default', documents['vocab.words']?.data || [])
  const result = {}
  for (const term of reading.terms) {
    if (typeof term.normalizedTerm !== 'string' || !term.normalizedTerm || term.id !== JSON.stringify(['term', term.normalizedTerm])) continue
    const { listId, wordId } = term.wordRef
    const collection = wordsByList.get(listId)
    const owner = (Array.isArray(collection) ? collection : collection?.words || [])
      .find(word => word?.id === wordId && word?.word?.trim().toLowerCase() === term.normalizedTerm)
    const current = previous?.[term.id]
    const title = owner?.word?.trim()
    const text = value => typeof value === 'string' ? value.trim() || null : null
    result[term.id] = {
      term: current?.term || (vocabularyKey(title) === term.normalizedTerm ? title : term.normalizedTerm),
      definition: current?.definition || text(owner?.meaning) || text(owner?.definition),
      phonetic: current?.phonetic || text(owner?.phonetic),
      example: current?.example || text(owner?.example)
    }
  }
  return result
}

export function translateReadingVocabBackupAnchor(text, anchor) {
  const { quote, before = '', after = '' } = anchor
  if (typeof quote !== 'string' || !quote || typeof before !== 'string' || typeof after !== 'string') return null
  const match = `${before}${quote}${after}`
  if ((!before && !after && match !== text) || !text.includes(match)) return null
  const index = text.indexOf(match)
  if (text.indexOf(match, index + 1) >= 0) return null
  const startOffset = index + before.length
  const endOffset = startOffset + quote.length
  return {
    quote, startOffset, endOffset, context: match,
    before: text.slice(Math.max(0, startOffset - 24), startOffset), after: text.slice(endOffset, endOffset + 24)
  }
}
