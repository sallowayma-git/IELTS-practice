import { t } from '../../i18n/index.js'
export const DICTATION_SNAPSHOT_KEY = 'vocabulary-dictation-session'
export const DICTATION_FAVORITES_ID = 'list:dictation-favorites'
export const DICTATION_FAVORITES_TITLE = '听写收藏'

export function dictationListTitle(list) {
  return list?.id === DICTATION_FAVORITES_ID ? t('vocabulary.dictation-favourites') : list?.title
}
export const DICTATION_SPELLING_LIST_ID = 'spelling-errors-master'
export const DICTATION_ANSWER_MAX_BYTES = 512

const VERSION = 1
const emptyCounts = () => ({ correct: 0, wrong: 0, skipped: 0 })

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

export function dictationMistakeItems(items, mistakes, minimum) {
  const wrong = new Map(mistakes.map(item => [item.itemId, item.wrongCount]))
  return items.filter(item => (wrong.get(item.id) || 0) >= minimum)
}

export function newDictationRound(items, { sessionId, title, random = Math.random }) {
  const remaining = wordIds(items)
  if (!remaining.length) return null
  for (let index = remaining.length - 1; index > 0; index--) {
    const other = Math.floor(random() * (index + 1))
    const moved = remaining[index]
    remaining[index] = remaining[other]
    remaining[other] = moved
  }
  return { version: VERSION, sessionId, title, remaining, missed: [], counts: emptyCounts(), feedback: null, pending: null }
}

export function restoreDictationRound(snapshot, items) {
  if (snapshot?.version !== VERSION || typeof snapshot.sessionId !== 'string' || !snapshot.sessionId) return null
  const available = new Set(wordIds(items))
  const keep = ids => Array.isArray(ids) ? wordIds(ids).filter(id => available.has(id)) : []
  const savedRemaining = Array.isArray(snapshot.remaining) ? wordIds(snapshot.remaining) : []
  const remaining = keep(savedRemaining)
  const missed = keep(snapshot.missed)
  const counts = emptyCounts()
  for (const kind of Object.keys(counts)) {
    const value = snapshot.counts?.[kind]
    if (Number.isSafeInteger(value) && value >= 0) counts[kind] = value
  }
  const command = snapshot.pending
  const pending = command && command.itemId === savedRemaining[0] && command.sessionId === snapshot.sessionId
    && typeof command.requestId === 'string' && typeof command.answeredAt === 'string'
    && (command.skipped === true || (command.skipped === false && typeof command.spellingAnswer === 'string')) ? command : null
  const savedFeedback = snapshot.feedback
  const feedback = !pending && savedFeedback && available.has(savedFeedback.itemId)
    && [true, false, null].includes(savedFeedback.correct) ? savedFeedback : null
  return {
    version: VERSION, sessionId: snapshot.sessionId,
    title: typeof snapshot.title === 'string' && snapshot.title ? snapshot.title : '听写',
    remaining: pending && !available.has(pending.itemId) ? [pending.itemId, ...remaining] : remaining,
    missed, counts, feedback, pending
  }
}

export function discardMissingDictationItem(round) {
  return { ...round, remaining: round.remaining.slice(1), pending: null }
}

export function prepareDictationAnswer(round, { requestId, spellingAnswer, skipped = false, answeredAt }) {
  const itemId = round?.remaining[0]
  if (!itemId || round.pending || round.feedback) return null
  const answer = String(spellingAnswer || '').trim()
  if (!skipped && !answer) return null
  if (!skipped && new TextEncoder().encode(answer).length > DICTATION_ANSWER_MAX_BYTES) {
    throw new Error(t('vocabulary.the-spelling-is-too-long-shorten-it'))
  }
  return {
    itemId, sessionId: round.sessionId, requestId, skipped, answeredAt,
    ...(skipped ? {} : { spellingAnswer: answer })
  }
}

export function finishDictationAnswer(round, result) {
  const pending = round.pending
  if (!pending || pending.itemId !== round.remaining[0] || result?.answerId !== pending.requestId
    || (pending.skipped ? result.correct !== null : typeof result.correct !== 'boolean')) {
    throw new Error(t('vocabulary.the-dictation-result-does-not-match-the'))
  }
  const outcome = result.correct === null ? 'skipped' : result.correct ? 'correct' : 'wrong'
  return {
    ...round,
    remaining: round.remaining.slice(1),
    missed: outcome === 'wrong' ? wordIds([...round.missed, pending.itemId]) : round.missed,
    counts: { ...round.counts, [outcome]: round.counts[outcome] + 1 },
    feedback: { itemId: pending.itemId, spellingAnswer: pending.spellingAnswer || '', correct: result.correct },
    pending: null
  }
}
