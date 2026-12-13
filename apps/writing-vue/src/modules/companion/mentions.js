import { listReadingAssets, searchReadingLibrary } from '@/api/reading-repository.js'
import { listListeningAssets } from '@/api/listening-repository.js'
import { listWritingTopics } from '@/api/topics-repository.js'
import { isJiufenAsset } from '@/api/jiufen.js'
import { isIdictationListeningPreview, isIdictationMaterial, isIdictationReading } from '@/api/idictation.js'
import { extractTextFromTiptap } from '@/utils/tiptap-text.js'

export function mentionAt(value, cursor) {
  const match = /(?:^|[^a-zA-Z0-9_@.])@([^@\n]{0,160})$/u.exec(value.slice(0, cursor))
  if (!match) return null
  return { start: cursor - match[1].length - 1, end: cursor, query: match[1].trim() }
}

function localAsset({ id, pdfOnly }) {
  return !pdfOnly && !isJiufenAsset(id) && !isIdictationListeningPreview(id)
    && !isIdictationMaterial(id) && !isIdictationReading(id)
}

export function createLibrarySearch() {
  let catalog
  async function load() {
    const results = await Promise.allSettled([listReadingAssets(), listListeningAssets()])
    return results.map((result, i) => result.value?.items.filter(localAsset).map(item => ({
      kind: i ? 'listening' : 'reading', id: item.id, title: item.title || item.id
    })))
  }
  return async query => {
    catalog ??= load()
    const [banks, writing, hits] = await Promise.all([
      catalog,
      listWritingTopics({ search: query }, { limit: 20 }).catch(() => null),
      query.length >= 2 ? searchReadingLibrary(query).catch(() => null) : []
    ])
    const incomplete = !writing || !hits || banks.some(bank => !bank)
    if (banks.some(bank => !bank)) catalog = null
    const byId = new Map((hits || []).map(hit => [hit.assetId, hit]))
    const needle = query.toLowerCase()
    const ranked = banks.flatMap(bank => (bank || []).flatMap(item => {
      const hit = item.kind === 'reading' && byId.get(item.id)
      const match = (item.title + ' ' + item.id).toLowerCase().includes(needle)
      return match || hit ? [{ ...item, hit, rank: match ? 0 : 1 }] : []
    }).slice(0, query ? 40 : 6))
    for (const row of writing?.data || []) {
      const text = extractTextFromTiptap(row.title_json).trim()
      if (text) ranked.push({ kind: 'writing', id: row.id, title: text, rank: 0 })
    }
    return { items: ranked.sort((a, b) => a.rank - b.rank), incomplete }
  }
}

export const fileTypes = '.txt,.md,.csv,.json,.tsv,.srt,.vtt,.log'
export async function readTextFile(file) {
  if (!file || file.size > 256 * 1024 || !fileTypes.split(',').some(ext => file.name.toLowerCase().endsWith(ext))) return null
  const text = await file.text()
  return /[\u0000-\u0008\u000b\u000e-\u001f\ufffd]/.test(text) ? null : text.trim()
}
