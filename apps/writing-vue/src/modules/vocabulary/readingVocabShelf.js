export function selectReadingShelfArticles(articles, { query = '', sort = 'recent', hasWords = false } = {}) {
  const match = String(query).trim().toLowerCase()
  const byTitle = (left, right) => left.title.localeCompare(right.title) || left.id.localeCompare(right.id)
  const byRecent = (left, right) => right.lastActivityAt - left.lastActivityAt || byTitle(left, right)
  const compare = {
    recent: byRecent,
    words: (left, right) => right.terms.length - left.terms.length || byRecent(left, right),
    title: byTitle
  }[sort] || byRecent

  return articles.filter(article => {
    if (hasWords && !article.terms.length) return false
    if (!match) return true
    return [article.title, article.category, article.sourceLabel, article.id, ...article.terms]
      .some(value => String(value ?? '').toLowerCase().includes(match))
  }).sort(compare)
}

export function hasLegacyReadingSource(item, assetId, source) {
  return item.sourceAssetId === assetId && item.tags?.includes('reading')
    && !source?.excluded?.includes(item.id) && !source?.occurrenceManaged?.includes(item.id)
}

export function readingVocabularyTxtFilename(title, date = new Date()) {
  const stamp = [date.getFullYear(), date.getMonth() + 1, date.getDate()]
    .map(part => String(part).padStart(2, '0')).join('-')
  const safeTitle = String(title).replace(/[\\/:*?"<>|]/g, '_').replace(/\s+/g, ' ').trim()
  return `${stamp}_${safeTitle}.txt`
}

export function removeReadingShelfOccurrence(source, record) {
  return {
    ...source,
    occurrences: source.occurrences.filter(row => row.id !== record.id),
    occurrenceManaged: [...new Set([...(source.occurrenceManaged || []), record.itemId])]
  }
}

export function detachReadingShelfRecord(source, itemIds, removeVisit) {
  const ids = new Set(itemIds)
  const occurrences = source.occurrences || []
  if (removeVisit) {
    for (const id of [...(source.manual || []), ...occurrences.map(row => row.itemId)]) ids.add(id)
  }
  return {
    ...source,
    occurrences: occurrences.filter(row => !ids.has(row.itemId)),
    manual: (source.manual || []).filter(id => !ids.has(id)),
    excluded: [...new Set([...(source.excluded || []), ...ids])],
    // The prior in-reader undo cannot resurrect an explicitly removed association.
    removed: {},
    ...(removeVisit ? { lastVisitedAt: null, shelfRemoved: true } : {})
  }
}

export function pickPassageWords(texts, lexicon, excluded = new Set(), limit = 24) {
  const terms = new Set()
  for (const text of texts) {
    if (typeof text !== 'string') continue
    for (const match of text.toLowerCase().matchAll(/\b[a-z]+(?:[-'’][a-z]+)*\b/g)) terms.add(match[0].replaceAll('’', "'"))
  }
  const picked = []
  const seen = new Set(excluded)
  for (const row of [...lexicon].sort((left, right) => right.freq - left.freq)) {
    const key = row.word.toLowerCase()
    if (!terms.has(key) || seen.has(key)) continue
    seen.add(key)
    picked.push(row)
    if (picked.length === limit) break
  }
  return picked
}
