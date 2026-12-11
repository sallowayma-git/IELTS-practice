import { t } from '../../i18n/index.js'
export const DICTATION_FAVORITES_ID = 'list:dictation-favorites'
export const DICTATION_FAVORITES_TITLE = '听写收藏'
export const DICTATION_SPELLING_LIST_ID = 'spelling-errors-master'

export function dictationListTitle(list) {
  return list?.id === DICTATION_FAVORITES_ID ? t('vocabulary.dictation-favourites') : list?.title
}

function wordIds(items) {
  return [...new Set(items.map(item => typeof item === 'string' ? item : item?.id).filter(id => typeof id === 'string' && id))]
}

export function changeDictationFavorite(lists, itemId, favorite) {
  const existing = lists.find(list => list.id === DICTATION_FAVORITES_ID)
  const list = existing || { id: DICTATION_FAVORITES_ID, title: DICTATION_FAVORITES_TITLE, members: [] }
  const members = favorite ? wordIds([...list.members, itemId]) : list.members.filter(id => id !== itemId)
  const updated = { ...list, members }
  return existing ? lists.map(entry => entry === existing ? updated : entry) : [...lists, updated]
}

/** Open mistakes (already without known words) written wrong at least `minimum` times, most missed first. */
export function dictationMistakeItems(items, mistakes, minimum) {
  const wrong = new Map(mistakes.map(item => [item.itemId, item.wrongCount]))
  return items.filter(item => (wrong.get(item.id) || 0) >= minimum)
    .sort((a, b) => wrong.get(b.id) - wrong.get(a.id))
}
