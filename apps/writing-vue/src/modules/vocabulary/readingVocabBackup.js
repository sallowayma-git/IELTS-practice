import { legacyBackupEnvelopes, vocabularyKey } from './vocabFileIO.js'

const TABLES = ['sources', 'articles', 'terms', 'associations', 'occurrences', 'visits']
const FENCES = ['articles', 'visits', 'terms', 'canonicalTerms', 'associations', 'occurrences']
const READING_STATE = 'vocab.readingState'
const LEGACY_WORDS = 'vocab.readingVocabWords'
const LEGACY_SHELF = 'vocab.readingBookshelfExams'
const key = (...parts) => JSON.stringify(parts)

function readMirror(envelopes, logicalKey) {
  const envelope = envelopes[logicalKey]
  if (!envelope || envelope.state === 'cleared') return []
  if (!Array.isArray(envelope.data)) throw new TypeError(`Invalid reading vocabulary mirror ${logicalKey}`)
  return envelope.data
}

function hasReadingMirrors(envelopes) {
  return envelopes && !Object.hasOwn(envelopes, READING_STATE)
    && (Object.hasOwn(envelopes, LEGACY_WORDS) || Object.hasOwn(envelopes, LEGACY_SHELF))
}

export function hasReadingVocabBackup(backup) {
  const envelopes = legacyBackupEnvelopes(backup)
  return Boolean(envelopes && (Object.hasOwn(envelopes, READING_STATE) || hasReadingMirrors(envelopes)))
}

export function prepareReadingVocabImport(backup) {
  const document = mergeReadingVocabBackup(null, backup)
  return { document, ownerHints: readingVocabBackupOwnerHints(null, backup, document.reading) }
}

function mirrorTime(value, fallback = '1970-01-01T00:00:00.000Z') {
  const time = new Date(typeof value === 'number' ? value : Date.parse(value))
  return Number.isFinite(time.getTime()) ? time.toISOString() : fallback
}

function mirrorArticle(row, examId, at) {
  const declared = row.source
  const hasDeclaredSource = (declared?.kind === 'builtin' || declared?.kind === 'imported') && declared.id
  const kind = hasDeclaredSource ? declared.kind : row.sourceKind === 'imported' ? 'imported' : 'builtin'
  const libraryId = String((hasDeclaredSource ? declared.id : row.libraryId || row.sourceId) || 'default').trim()
  const source = { id: key('source', kind, libraryId), kind, libraryId }
  const title = String(row.examTitle || row.title || '').trim()
  const article = {
    id: key('article', source.id, examId), sourceId: source.id, examId, title,
    titleUpdatedAt: title ? at : null, createdAt: at, updatedAt: at
  }
  return { source, article }
}

function sourceFromArticleId(articleId, examId) {
  if (typeof articleId !== 'string') return null
  try {
    const [kind, sourceId, id] = JSON.parse(articleId)
    if (kind !== 'article' || id !== examId || key('article', sourceId, id) !== articleId) return null
    const [tag, sourceKind, libraryId] = JSON.parse(sourceId)
    if (tag !== 'source' || !['builtin', 'imported'].includes(sourceKind) || typeof libraryId !== 'string'
        || !libraryId.trim() || key('source', sourceKind, libraryId) !== sourceId) return null
    return { kind: sourceKind, id: libraryId }
  } catch {
    return null
  }
}

function mirrorOccurrence(highlight, relation, term, at) {
  const quote = String(highlight.quote || highlight.text || term)
  const { startOffset, endOffset } = highlight
  if (!Number.isSafeInteger(startOffset) || startOffset < 0 || !Number.isSafeInteger(endOffset)
    || endOffset - startOffset !== quote.length || quote.trim().toLowerCase() !== term) return null
  const scopeId = String(highlight.scopeId || highlight.scope || 'passage').trim()
  const contentVersion = String(highlight.contentVersion || 'legacy-v1').trim()
  if (!scopeId || !contentVersion) return null
  return {
    id: key('occurrence', relation.articleId, relation.termId, scopeId, contentVersion, startOffset, endOffset),
    associationId: relation.id, scopeId, contentVersion, startOffset, endOffset, quote,
    before: String(highlight.before || ''), after: String(highlight.after || ''), createdAt: at, updatedAt: at
  }
}

// Pre-graph exports stored article visits and selected words in separate mirrors.
// Recreate their deterministic graph identities before applying the usual merge and deletion fences.
function convertReadingMirrors(envelopes) {
  const rows = Object.fromEntries(TABLES.map(table => [table, new Map()]))
  const store = (table, row) => {
    const existing = rows[table].get(row.id)
    rows[table].set(row.id, existing ? mergeRow(table, existing, row) : row)
  }
  const visit = (row, examId, firstVisitedAt, lastVisitedAt = firstVisitedAt) => {
    const { source, article } = mirrorArticle(row, examId, firstVisitedAt)
    store('sources', source)
    store('articles', { ...article, updatedAt: lastVisitedAt, titleUpdatedAt: article.title ? lastVisitedAt : null })
    store('visits', { id: article.id, articleId: article.id, firstVisitedAt, lastVisitedAt })
    return article
  }
  for (const row of readMirror(envelopes, LEGACY_WORDS)) {
    if (typeof row?.word !== 'string' || !row.word.trim()) continue
    const term = row.word.trim().toLowerCase()
    const termId = key('term', term)
    const at = mirrorTime(row.createdAt)
    const highlights = Array.isArray(row.highlights) ? row.highlights.filter(Boolean) : []
    const examIds = new Set([row.examId, ...highlights.map(highlight => highlight.examId)].filter(Boolean).map(id => String(id).trim()).filter(Boolean))
    if (!examIds.size) continue
    const wordRef = row.wordRef?.listId && row.wordRef?.wordId
      ? { listId: row.wordRef.listId, wordId: row.wordRef.wordId }
      : { listId: 'reading-highlights', wordId: typeof row.id === 'string' && row.id.trim() ? row.id : key('reading-word', term) }
    store('terms', { id: termId, normalizedTerm: term, wordRef, createdAt: at })
    for (const examId of examIds) {
      const matched = highlights.filter(highlight => String(highlight.examId || row.examId).trim() === examId)
      const associate = article => {
        const relation = { id: key('association', article.id, termId), articleId: article.id, termId, manual: true, createdAt: at, updatedAt: at }
        store('associations', relation)
        return relation
      }
      const sources = matched.map(highlight => sourceFromArticleId(highlight.articleId, examId))
      const declared = sources.filter(Boolean)
      const unique = new Map(declared.map(source => [key(source.kind, source.id), source]))
      const primary = sourceFromArticleId(row.articleId, examId) || (unique.size === 1 ? declared[0] : null)
      const hasNamedSource = row.source?.id || row.libraryId || row.sourceId
      if (primary || hasNamedSource || !unique.size) associate(visit(primary ? { ...row, source: primary } : row, examId, at))
      for (const [index, highlight] of matched.entries()) {
        const source = sources[index] || primary
        if (!source && unique.size && !hasNamedSource) continue
        const relation = associate(visit(source ? { ...row, source } : row, examId, at))
        const occurrence = mirrorOccurrence(highlight, relation, term, at)
        if (occurrence) store('occurrences', occurrence)
      }
    }
  }
  for (const row of readMirror(envelopes, LEGACY_SHELF)) {
    const examId = row?.examId && String(row.examId).trim()
    if (!examId) continue
    const first = mirrorTime(row.firstUsedAt)
    const last = mirrorTime(row.lastOpenedAt, first)
    visit(row, examId, first < last ? first : last, first < last ? last : first)
  }
  const reading = Object.fromEntries(TABLES.map(table => [table, [...rows[table].values()]]))
  return { schemaVersion: 1, generation: 'initial', reading, tombstones: {} }
}

function readDocument(value) {
  const envelopes = legacyBackupEnvelopes(value)
  if (hasReadingMirrors(envelopes)) return convertReadingMirrors(envelopes)
  const envelope = envelopes?.[READING_STATE]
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

function mergeRow(table, local, row) {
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
  return merged
}

function mergeRows(table, existing, incoming) {
  const rows = new Map((existing || []).map(row => [row.id, row]))
  for (const row of incoming || []) {
    const local = rows.get(row.id)
    rows.set(row.id, local ? mergeRow(table, local, row) : row)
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

export function removeReadingVocabBackupArticle(document, articleId, { termIds, removeVisit = false, now = new Date() } = {}) {
  const { reading } = readDocument(document)
  if (!(reading.articles || []).some(article => article.id === articleId)) return document
  const selected = termIds == null ? null : new Set(termIds)
  const relations = (reading.associations || []).filter(row => row.articleId === articleId && (!selected || selected.has(row.termId)))
  const visit = (reading.visits || []).find(row => row.articleId === articleId)
  const stamp = dates => ({
    at: new Date(dates.reduce((latest, value) => Math.max(latest, Date.parse(value) || 0), now.getTime())).toISOString()
  })
  const tombstones = selected
    ? { associations: Object.fromEntries(relations.map(row => [row.id, stamp([row.updatedAt])])) }
    : { articles: { [articleId]: stamp(relations.map(row => row.updatedAt)) } }
  if (removeVisit) tombstones.visits = { [articleId]: stamp([visit?.lastVisitedAt]) }
  return mergeReadingVocabBackup(document, { schemaVersion: 1, generation: document.generation, reading: {}, tombstones })
}

// Exact binding and anchor translation require the target content. When a resolver
// has no match, keep the legacy record in its original document for a future import.
export function resolveReadingVocabBackup(document, { resolveAsset, resolveItemId, resolveAnchor }) {
  const { reading, tombstones } = mergeReadingVocabBackup(null, document)
  const sources = new Map(reading.sources.map(source => [source.id, source]))
  const terms = new Map(reading.terms.map(term => [term.id, term]))
  const visits = new Map(reading.visits.map(visit => [visit.articleId, visit]))
  const populated = new Set(reading.associations.map(row => row.articleId))
  const activeArticles = reading.articles.filter(article => !tombstones.visits[article.id] || visits.has(article.id) || populated.has(article.id))
  const articles = new Map()
  const ignoredAssets = new Set()
  const legacyArticles = new Map()
  for (const article of activeArticles) {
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
  const unavailable = new Map(activeArticles.filter(article => !articles.has(article.id)).map(article => [article.id, {
    article, visit: visits.get(article.id), terms: new Map()
  }]))
  const occurrenceCounts = new Map()
  for (const row of reading.occurrences) {
    occurrenceCounts.set(row.associationId, (occurrenceCounts.get(row.associationId) || 0) + 1)
  }
  for (const row of reading.associations) {
    const target = unavailable.get(row.articleId)
    const term = terms.get(row.termId)
    const pending = occurrenceCounts.get(row.id) || 0
    if (target && term?.normalizedTerm && (row.manual || pending)) target.terms.set(term.normalizedTerm, { term, pending })
  }
  return {
    articles: [...articles.values()], manual: [...associations.values()].filter(row => row.manual), occurrences,
    unavailable: [...unavailable.values()], missingArticles: unavailable.size,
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
  const documents = legacyBackupEnvelopes(backup) || {}
  const wordsByList = new Map(Object.entries(documents['vocab.lists']?.data || {}))
  wordsByList.set('default', documents['vocab.words']?.data || [])
  const legacyWords = new Map()
  if (hasReadingMirrors(documents)) {
    for (const row of readMirror(documents, LEGACY_WORDS)) {
      if (typeof row?.word !== 'string') continue
      const normalized = row.word.trim().toLowerCase()
      if (!legacyWords.has(normalized)) legacyWords.set(normalized, row)
    }
  }
  const result = {}
  for (const term of reading.terms) {
    if (typeof term.normalizedTerm !== 'string' || !term.normalizedTerm || term.id !== JSON.stringify(['term', term.normalizedTerm])) continue
    const { listId, wordId } = term.wordRef || {}
    const collection = wordsByList.get(listId)
    const owner = (Array.isArray(collection) ? collection : collection?.words || [])
      .find(word => word?.id === wordId && word?.word?.trim().toLowerCase() === term.normalizedTerm)
      || legacyWords.get(term.normalizedTerm)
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

export function readingVocabBackupAnchorArea(scopeId) {
  return /^(passage|questions)(?:$|\/|-[0-9]+$)/u.exec(scopeId)?.[1] || null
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
