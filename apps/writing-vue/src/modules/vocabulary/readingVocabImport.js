import { listVocab, upsertVocab } from '@/api/enrichment-repository.js'
import { listSettings, upsertSetting } from '@/api/settings-repository.js'
import { listReadingAssets } from '@/api/reading-repository.js'
import { loadVocabulary } from './loadVocabulary.js'
import { getReadingVocabImport, readReadingVocabSources, saveReadingVocabImport } from './readingVocabOccurrences.js'
import { findReadingVocabBackupAsset, mergeReadingVocabBackup, removeReadingVocabBackupArticle, resolveReadingVocabBackup } from './readingVocabBackup.js'
import { vocabularyKey } from './vocabFileIO.js'

const INBOX = 'vocabulary-reading-import-inbox'
let importTail = Promise.resolve()

export function mergeReadingVocabImports(previous, candidate) {
  if (!previous) return candidate
  return {
    document: mergeReadingVocabBackup(previous.document, candidate.document),
    ownerHints: { ...candidate.ownerHints, ...previous.ownerHints },
    boundItems: { ...candidate.boundItems, ...previous.boundItems }
  }
}

export function planReadingVocabImport(candidate, assets, words, includeNew = false) {
  const existing = new Map(words.map(item => [vocabularyKey(item.term), item.id]))
  const newWords = new Map()
  const boundItems = Object.create(null)
  const projection = resolveReadingVocabBackup(candidate.document, {
    resolveAsset: (source, article) => findReadingVocabBackupAsset(assets, source, article),
    resolveItemId: (_, term) => {
      if (existing.has(term)) {
        boundItems[term] = existing.get(term)
        return boundItems[term]
      }
      if (!includeNew || !term || vocabularyKey(term) !== term || Object.hasOwn(candidate.boundItems || {}, term)) return null
      const hint = candidate.ownerHints[JSON.stringify(['term', term])]
      if (!hint) return null
      newWords.set(term, hint)
      return term
    },
    resolveAnchor: (_, anchor) => anchor
  })
  return { projection, boundItems, newWords: [...newWords.values()] }
}

function serializeImport(work) {
  const operation = importTail.then(work)
  importTail = operation.catch(() => undefined)
  return operation
}

async function applyImport(candidate, assets, words) {
  const previous = getReadingVocabImport(await readReadingVocabSources())
  const combined = mergeReadingVocabImports(previous, candidate)
  const { newWords } = planReadingVocabImport(combined, assets, words, true)
  const created = []
  for (const hint of newWords) {
    const { item } = await upsertVocab({ ...hint, tags: ['reading'] })
    if (!item) throw new Error('Reading vocabulary item was not saved')
    created.push(item)
  }
  const { projection, boundItems } = planReadingVocabImport(combined, assets, [...words, ...created])
  await saveReadingVocabImport({ ...combined, boundItems: { ...combined.boundItems, ...boundItems } }, projection)
  return { projection, created }
}

export function commitReadingVocabImport(candidate, assets, words) {
  return serializeImport(() => applyImport(candidate, assets, words))
}

export function removeUnavailableReadingVocab(articleId, options, assets, words) {
  return serializeImport(async () => {
    const previous = getReadingVocabImport(await readReadingVocabSources())
    if (!previous) return
    const document = removeReadingVocabBackupArticle(previous.document, articleId, options)
    if (document === previous.document) return
    const next = { ...previous, document }
    const { projection } = planReadingVocabImport(next, assets, words)
    await saveReadingVocabImport(next, projection)
  })
}

export function resumeReadingVocabImports() {
  return serializeImport(async () => {
    const { items } = await listSettings(INBOX)
    const pending = items.filter(item => item.value)
    if (!pending.length) return 0
    const [library, vocabulary] = await Promise.all([
      listReadingAssets(),
      loadVocabulary(async (limit, offset) => (await listVocab(limit, offset)).items, 500)
    ])
    const assets = new Map(library.items.map(asset => [asset.id, asset]))
    const words = [...vocabulary]
    for (const { key, value } of pending) {
      const { created } = await applyImport(value, assets, words)
      words.push(...created)
      await upsertSetting(INBOX, key, null)
    }
    return pending.length
  })
}
