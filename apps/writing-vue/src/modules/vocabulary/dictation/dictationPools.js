// Word pools: where a round's words come from.
import { t } from '../../../i18n/index.js'
import { listVocabDictationMistakes } from '@/api/vocab-dictation-repository.js'
import { listSettings } from '@/api/settings-repository.js'
import { dataListId, loadCustomVocabLists, loadStudyVocabulary, withListContent } from '../vocabStudyLists.js'
import { readVocabNotes } from '../vocabNotes.js'
import { DICTATION_FAVORITES_ID, DICTATION_SPELLING_LIST_ID, dictationMistakeItems } from '../vocabDictationCore.js'

export const POOL_KINDS = Object.freeze(['listeningMistakes', 'dictationMistakes', 'favorites', 'lists'])

const POOL_LABEL_KEYS = {
  listeningMistakes: 'vocabulary.all-listening-mistakes',
  dictationMistakes: 'vocabulary.words-missed-in-dictation',
  favorites: 'vocabulary.dictation-favourites',
  lists: 'vocabulary.selected-word-lists'
}

export function poolLabelKey(kind) {
  return POOL_LABEL_KEYS[kind]
}

function singleListId(spec) {
  if (spec.kind === 'listeningMistakes') return DICTATION_SPELLING_LIST_ID
  if (spec.kind === 'favorites') return DICTATION_FAVORITES_ID
  return spec.kind === 'lists' && spec.listIds.length === 1 ? spec.listIds[0] : null
}

async function listItems(spec, items, restoring = false, customLists) {
  const ids = spec.kind === 'listeningMistakes' ? [DICTATION_SPELLING_LIST_ID] : spec.listIds
  const named = customLists ?? (ids.some(id => typeof id === 'string' && id.startsWith('list:')) ? await loadCustomVocabLists() : [])
  const [lists, { items: content }, notes] = await Promise.all([
    Promise.all(ids.map(id => loadStudyVocabulary(id, items, named))),
    listSettings('vocabulary-list-content'),
    ids.some(id => dataListId(id) === 'reading-highlights') ? readVocabNotes() : {}
  ])
  const available = lists.filter((list, index) => list.listId === ids[index])
  if (!restoring && available.length !== ids.length) throw new Error(t('vocabulary.selected-lists-are-unavailable-choose-them-again'))
  const projected = new Map()
  for (const list of available) {
    for (const item of withListContent(list.items, list.listId, content, notes)) {
      if (!projected.has(item.id)) projected.set(item.id, item)
    }
  }
  return { items: [...projected.values()], label: available.map(list => list.title).join(' + ') }
}

export async function restorePoolItems(spec, ctx) {
  if (spec?.kind === 'favorites') return (await loadPool(spec, ctx)).items
  if (!['lists', 'listeningMistakes', 'scoped'].includes(spec?.kind)) return null
  const listIds = Array.isArray(spec.listIds) ? spec.listIds : []
  return (await listItems({ ...spec, listIds }, ctx.items, true, ctx.lists)).items
}

/** spec = { kind, minimum, listIds }; ctx = { items (library), favorites (ids) } -> { items, listId, label } */
export async function loadPool(spec, ctx) {
  const listId = singleListId(spec)
  if (spec.kind === 'dictationMistakes') {
    const mistakes = await listVocabDictationMistakes()
    return { items: dictationMistakeItems(ctx.items, mistakes, spec.minimum), listId, label: t(POOL_LABEL_KEYS[spec.kind]) }
  }
  if (spec.kind === 'favorites') {
    const byId = new Map(ctx.items.map(item => [item.id, item]))
    return { items: ctx.favorites.map(id => byId.get(id)).filter(Boolean), listId, label: t(POOL_LABEL_KEYS[spec.kind]) }
  }
  const loaded = await listItems(spec, ctx.items)
  const label = spec.kind === 'lists' && loaded.label ? loaded.label : t(POOL_LABEL_KEYS[spec.kind])
  return { items: loaded.items, listId, label }
}
