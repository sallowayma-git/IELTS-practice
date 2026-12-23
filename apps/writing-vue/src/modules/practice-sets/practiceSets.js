// Pure rules behind the set pages. Text is referred to by message key.

export const MAX_MEMBERS = 12
export const ACTIVITIES = ['reading', 'listening', 'writing']

export const ACTIVITY_KEYS = { reading: 'sets.reading', listening: 'sets.listening', writing: 'sets.writing' }
export const STATE_KEYS = { new: 'sets.state-new', started: 'sets.state-started', done: 'sets.state-done' }
const ERROR_KEYS = {
  'practice_sets.title': 'sets.error-title',
  'practice_sets.count': 'sets.error-count',
  'practice_sets.repeated': 'sets.error-repeated',
  'practice_sets.missing_paper': 'sets.error-missing',
  'practice_sets.not_found': 'sets.error-not-found',
  'practice_sets.closed': 'sets.error-closed',
  'practice_sets.audio_missing': 'sets.error-audio'
}

export const errorKey = code => ERROR_KEYS[code] || 'sets.error-failed'

export const isDone = item => Boolean(item.submittedAt)
export const itemState = item => isDone(item) ? 'done' : item.openedAt ? 'started' : 'new'
export const nextItem = items => items.find(item => !isDone(item)) || null
export const doneCount = items => items.filter(isDone).length

// The recording of an authored paper can be absent; a submitted member does not need it.
export const needsRecording = item => Boolean(item.audioMissing) && !isDone(item)
/** A set member that keeps the set from being started. */
export const isBlocked = paper => Boolean(paper.missing || paper.audioMissing)

export function practiceRoute(item) {
  if (item.activity === 'writing') {
    return { name: 'Compose', query: { topicId: item.assetId, taskType: item.taskType || 'task2' } }
  }
  const name = item.activity === 'listening' ? 'PracticeListening' : 'PracticeReading'
  return { name, params: { assetId: item.assetId } }
}

export function reviewRoute(item) {
  const { activity, assetId, attemptId } = item
  if (!attemptId) return null
  if (activity === 'writing') return { name: 'Result', params: { sessionId: attemptId } }
  if (activity === 'listening') return { name: 'PracticeListeningReview', params: { assetId, attemptId } }
  return { name: 'PracticeReadingReview', params: { assetId, sessionId: attemptId } }
}

const hasNumber = value => typeof value === 'number' && Number.isFinite(value)

/** Correct answers per marked subject and one entry per essay; never a combined band. */
export function summarize(items) {
  const marked = activity => {
    const scored = items.filter(item => item.activity === activity && hasNumber(item.correctCount) && item.questionCount > 0)
    if (!scored.length) return null
    return {
      activity,
      correct: scored.reduce((sum, item) => sum + item.correctCount, 0),
      total: scored.reduce((sum, item) => sum + item.questionCount, 0)
    }
  }
  return {
    marked: ['reading', 'listening'].map(marked).filter(Boolean),
    essays: items.filter(item => item.activity === 'writing' && isDone(item))
      .map(item => ({ item, band: hasNumber(item.scoreValue) ? item.scoreValue : null }))
  }
}

/** A copy with the entry at `index` moved one step up (-1) or down (+1). */
export function moveEntry(list, index, step) {
  const to = index + step
  if (index < 0 || index >= list.length || to < 0 || to >= list.length) return list
  const next = [...list]
  next.splice(to, 0, ...next.splice(index, 1))
  return next
}

export function searchPapers(papers, query) {
  const needle = query.trim().toLowerCase()
  return needle ? papers.filter(paper => paper.title.toLowerCase().includes(needle)) : papers
}
