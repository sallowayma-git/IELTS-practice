// Word pools: where a round's words come from.
import { t } from '../../../i18n/index.js'
import { listVocabDictationMistakes } from '@/api/vocab-dictation-repository.js'
import { loadStudyVocabulary } from '../vocabStudyLists.js'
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

async function listItems(spec, ctx) {
  const ids = spec.kind === 'listeningMistakes' ? [DICTATION_SPELLING_LIST_ID] : spec.listIds
  const lists = await Promise.all(ids.map(id => loadStudyVocabulary(id, ctx.items)))
  if (lists.some((list, index) => list.listId !== ids[index])) throw new Error(t('vocabulary.selected-lists-are-unavailable-choose-them-again'))
  return { items: lists.flatMap(list => list.items), label: lists.map(list => list.title).join(' + ') }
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
  const loaded = await listItems(spec, ctx)
  const label = spec.kind === 'lists' && loaded.label ? loaded.label : t(POOL_LABEL_KEYS[spec.kind])
  return { items: loaded.items, listId, label }
}
