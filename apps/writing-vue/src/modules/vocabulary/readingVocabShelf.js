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
  const pending = source.legacyPending || []
  const occurrences = source.occurrences || []
  for (const group of [source.manual || [], source.legacyManual || [], pending.map(row => row.itemId), occurrences.map(row => row.itemId)]) {
    if (removeVisit) group.forEach(id => ids.add(id))
  }
  const matches = row => ids.has(row.itemId)
  const removedOccurrences = new Set(occurrences.filter(matches).map(row => row.id))
  const removedLegacy = Object.entries(source.legacyFound || {})
    .filter(([, id]) => removedOccurrences.has(id)).map(([id]) => id)
  return {
    ...source,
    occurrences: occurrences.filter(row => !matches(row)),
    manual: (source.manual || []).filter(id => !ids.has(id)),
    legacyManual: (source.legacyManual || []).filter(id => !ids.has(id)),
    legacyPending: pending.filter(row => !matches(row)),
    legacyRemoved: [...new Set([...(source.legacyRemoved || []), ...removedLegacy, ...pending.filter(matches).map(row => row.anchor.id)])],
    excluded: [...new Set([...(source.excluded || []), ...ids])],
    // The prior in-reader undo cannot resurrect an explicitly removed association.
    removed: {},
    ...(removeVisit ? { lastVisitedAt: null, legacyVisit: null, shelfRemoved: true } : {})
  }
}
