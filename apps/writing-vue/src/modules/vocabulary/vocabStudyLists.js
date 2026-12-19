import { t } from '../../i18n/index.js'
import { listSettings } from '@/api/settings-repository.js'
import { setPreferenceDurable } from '@/composables/useTauriPreferences.js'
import { listBooks, listBookMemberIds, listBookUnits } from '@/api/vocabulary-books.js'
import { listVocab } from '@/api/enrichment-repository.js'
import { loadVocabulary } from './loadVocabulary.js'
import { indexCoreVocabulary, orderCoreVocabulary, projectLegacyReadingPhonetic } from './vocabFileIO.js'
import { vocabNoteFor } from './vocabNotes.js'

export { orderCoreVocabulary } from './vocabFileIO.js'

export const VOCAB_CUSTOM_LISTS_KEY = 'vocabulary-custom-lists'

export const VOCAB_STUDY_LISTS = Object.freeze([
  { id: 'default', get title() { return t('vocabulary.core-ielts-vocabulary-2') }, tag: 'ielts-core' },
  { id: 'spelling-errors-p1', get title() { return t('vocabulary.part-1-spelling-mistakes') }, tag: 'listening-spelling-p1', editable: true, spellingField: 'p1' },
  { id: 'spelling-errors-p4', get title() { return t('vocabulary.part-4-spelling-mistakes') }, tag: 'listening-spelling-p4', editable: true, spellingField: 'p4' },
  { id: 'spelling-errors-master', get title() { return t('vocabulary.all-spelling-mistakes') }, tag: 'listening-spelling', editable: true, spellingField: 'count' },
  { id: 'custom', get title() { return t('vocabulary.custom-word-lists') }, tag: 'custom' },
  { id: 'reading-highlights', get title() { return t('vocabulary.reading-highlights') }, tag: 'reading', editable: true },
  { id: 'listening', get title() { return t('vocabulary.listening-favourites') }, tag: 'listening' },
  { id: 'all', get title() { return t('vocabulary.all-saved-words') } }
])

const LISTENING_TAGS = ['listening', 'listening-spelling', 'listening-spelling-p1', 'listening-spelling-p4']
const hasTag = (item, tags) => (item.tags || []).some(tag => tags.includes(tag))

/**
 * The three quick filters of the word list page. They select words across the
 * built-in lists; `base` is the list whose notes, edits and evidence they use.
 */
export const VOCAB_VIEW_SCOPES = Object.freeze([
  { id: 'view:listening', get title() { return t('vocabulary.scope-listening') }, base: 'spelling-errors-master', match: item => hasTag(item, LISTENING_TAGS) },
  { id: 'view:dictated', get title() { return t('vocabulary.scope-dictated') }, base: 'all', match: item => item.dictated === true },
  { id: 'view:reading', get title() { return t('vocabulary.scope-reading') }, base: 'reading-highlights', match: item => hasTag(item, ['reading']) }
])

export const viewScopeOf = listId => VOCAB_VIEW_SCOPES.find(scope => scope.id === listId)

/** Id under which a list keeps its content patches, notes and imported metadata. */
export const dataListId = listId => viewScopeOf(listId)?.base ?? listId

export async function loadCustomVocabLists() {
  const { items } = await listSettings('frontend-preferences')
  const saved = items.find(item => item.key === VOCAB_CUSTOM_LISTS_KEY)?.value
  return validCustomVocabLists(saved)
}

function validCustomVocabLists(saved) {
  return Array.isArray(saved) ? saved.filter(list =>
    typeof list?.id === 'string' && list.id.startsWith('list:') &&
    typeof list.title === 'string' && Array.isArray(list.members)) : []
}

let customListsTail = Promise.resolve()

/**
 * Apply one change to the stored custom lists. Every write re-reads the stored
 * value first, so a list that arrived by device sync is never erased by a page
 * that loaded before it. Writes run one after another; return the same array
 * from `update` to skip the write.
 */
export function updateCustomVocabLists(update) {
  const task = customListsTail.then(async () => {
    const { items } = await listSettings('frontend-preferences')
    const stored = items.find(item => item.key === VOCAB_CUSTOM_LISTS_KEY)?.value
    // A stored value we cannot read is a failed read: writing over it would wipe it.
    if (stored !== undefined && !Array.isArray(stored)) throw new Error('Custom vocabulary lists are unreadable; refusing to overwrite them.')
    const current = validCustomVocabLists(stored)
    const next = update(current)
    if (next !== current) await setPreferenceDurable(VOCAB_CUSTOM_LISTS_KEY, next)
    return next
  })
  customListsTail = task.catch(() => undefined)
  return task
}

export function builtInVocabulary(list, items) {
  return list.tag ? items.filter(item => (item.tags || []).includes(list.tag)) : items
}

export function studyListCounts(items, customLists = []) {
  const ids = new Set()
  const tags = new Map()
  for (const item of items) {
    ids.add(item.id)
    for (const tag of new Set(item.tags || [])) tags.set(tag, (tags.get(tag) ?? 0) + 1)
  }
  return Object.fromEntries([
    ...VOCAB_STUDY_LISTS.map(list => [list.id, list.tag ? tags.get(list.tag) ?? 0 : items.length]),
    ...VOCAB_VIEW_SCOPES.map(scope => [scope.id, items.filter(scope.match).length]),
    ...customLists.map(list => [list.id, [...new Set(list.members)].filter(id => ids.has(id)).length])
  ])
}

export function namedVocabulary(list, items) {
  const inventory = new Map(items.map(item => [item.id, item]))
  return [...new Set(list.members)].map(id => inventory.get(id)).filter(Boolean)
}

export function loadPersonalVocabulary() {
  return loadVocabulary(async (limit, offset) => (await listVocab(limit, offset)).items)
}

export function bookVocabulary(members, items) {
  // A concurrent import can change membership between the two reads. Never
  // start a partial queue. A regular reload will fetch a fresh inventory.
  const selected = namedVocabulary({ members }, items)
  if (selected.length !== members.length) throw new Error('Vocabulary book membership changed')
  return selected
}

export function bookStudyListId(bookId, unitId) {
  const book = `book:${encodeURIComponent(bookId)}`
  return unitId ? `${book}/unit:${encodeURIComponent(unitId)}` : book
}

export function decodeBookStudyListId(listId) {
  if (typeof listId !== 'string' || !listId.startsWith('book:')) return null
  const [book, unit] = listId.slice(5).split('/unit:')
  try {
    return { bookId: decodeURIComponent(book), unitId: unit ? decodeURIComponent(unit) : '' }
  } catch {
    return null
  }
}

let coreIndexPromise

export function loadCoreVocabularyIndex() {
  coreIndexPromise ??= import('../../../../../assets/wordlists/ielts_core.json')
    .then(({ default: entries }) => indexCoreVocabulary(entries))
    .catch(error => {
      coreIndexPromise = undefined
      throw error
    })
  return coreIndexPromise
}

export async function loadStudyVocabulary(listId, allItems) {
  const builtin = VOCAB_STUDY_LISTS.find(list => list.id === listId)
  if (builtin) {
    if (builtin.id === 'default') return defaultVocabulary(allItems)
    return { items: builtInVocabulary(builtin, allItems), title: builtin.title, listId: builtin.id }
  }
  const view = viewScopeOf(listId)
  if (view) return { items: allItems.filter(view.match), title: view.title, listId: view.id }
  if (typeof listId === 'string' && listId.startsWith('list:')) {
    const list = (await loadCustomVocabLists()).find(entry => entry.id === listId)
    if (list) {
      return { items: namedVocabulary(list, allItems), title: list.title, listId: list.id }
    }
  }
  const bookScope = decodeBookStudyListId(listId)
  if (bookScope) {
    const { bookId, unitId } = bookScope
    const [books, units] = await Promise.all([listBooks(), unitId ? listBookUnits(bookId) : []])
    const chosenBook = books?.find(entry => entry.id === bookId)
    const chosenUnit = units?.find(entry => entry.id === unitId)
    if (chosenBook && (!unitId || chosenUnit)) {
      return {
        items: bookVocabulary(await listBookMemberIds(bookId, unitId), allItems),
        title: chosenUnit?.title || chosenBook.title,
        listId: bookStudyListId(bookId, unitId)
      }
    }
  }
  return defaultVocabulary(allItems)
}

/** Applies a list's own edits (definition, example, flags) over the shared word records. */
export function withListContent(items, listId, contentRows = [], notes = {}) {
  const base = dataListId(listId)
  const content = contentRows.find(row => row.key === base)?.value || {}
  if (base === 'all' && !Object.keys(content).length) return items
  return items.map(item => {
    const patch = Object.hasOwn(content, item.id) ? content[item.id] : null
    const selected = { ...item }
    if (patch) {
      for (const field of ['definition', 'example', 'phonetic', 'freq', 'importance',
        'pronunciationRisk', 'spellingRisk', 'topic', 'synonymGroup']) {
        if (Object.hasOwn(patch, field)) selected[field] = patch[field]
      }
    }
    if (patch && Object.hasOwn(patch, 'phonetic')) return selected
    return projectLegacyReadingPhonetic(selected, base, vocabNoteFor(notes, base, item.id))
  })
}

/** `vocab_list_metadata` rows of one list, as a Map of word id to its metadata. */
export function scopedVocabularyMetadata(rows, listId) {
  const base = dataListId(listId)
  return new Map(rows.filter(row => row.listId === base).map(row => [row.itemId, row.metadata]))
}

export function orderRestoredVocabulary(items, rows, listId) {
  const ids = rows.find(row => row.key === dataListId(listId))?.value
  if (!Array.isArray(ids)) return items
  const rank = new Map(ids.map((id, index) => [id, index]))
  return [...items].sort((left, right) => (rank.get(left.id) ?? ids.length) - (rank.get(right.id) ?? ids.length))
}

export function spellingEvidenceForList(evidence, listId) {
  if (!evidence) return null
  const field = VOCAB_STUDY_LISTS.find(list => list.id === dataListId(listId))?.spellingField
  if (!field || !evidence[field]) return null
  const latest = { p1: evidence.lastP1, p4: evidence.lastP4 }[field]
  const current = field === 'count' || Number(evidence.last?.section) === Number(field.slice(1))
    ? { entry: evidence.last, assetId: evidence.assetId, attemptId: evidence.attemptId }
    : null
  return { ...(latest || current), count: evidence[field] ?? 0 }
}

async function defaultVocabulary(items) {
  const list = VOCAB_STUDY_LISTS[0]
  const words = orderCoreVocabulary(builtInVocabulary(list, items), await loadCoreVocabularyIndex())
  return { items: words, title: list.title, listId: list.id }
}

export function wordIsLearned(item) {
  return Boolean(item.review?.lastReviewedAt || item.review?.dueAt || (item.review?.correctCount ?? 0) > 0)
}

export function wordIsMastered(item, target) {
  return (item.review?.correctCount ?? 0) >= target
}

export function studyWordStatus(item, target, now) {
  if (Date.parse(item.review?.dueAt) <= now) return 'due'
  if (wordIsMastered(item, target)) return 'mastered'
  return wordIsLearned(item) ? 'scheduled' : 'fresh'
}
