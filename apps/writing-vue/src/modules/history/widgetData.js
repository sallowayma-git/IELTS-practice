import { invokeCommand, unwrapCommandResponse } from '@/api/tauri-bridge.js'
import { getWritingHistoryStatistics, listHistory } from '@/api/history-repository.js'
import { ACTIVITIES, toRecord } from './records.js'
import { QUESTION_KIND_LABELS } from '@/modules/practice-reading/readingTags.js'
import { LISTENING_KIND_LABELS } from '@/modules/practice-listening/listeningTags.js'
import { t } from '@/i18n/index.js'
import { addDays } from '../checklist/checklistCore.js'
import { practiceDay } from '../../utils/practice-day.js'

// Owned by HistoryPage, shared across its two layouts. Never retain a rejected request.
export function createWidgetCache() {
  const entries = new Map()
  return {
    clear: () => entries.clear(),
    get(key, load) {
      const id = JSON.stringify(key)
      if (entries.has(id)) return entries.get(id)
      const pending = Promise.resolve().then(load).catch(error => {
        if (entries.get(id) === pending) entries.delete(id)
        throw error
      })
      if (entries.size >= 32) entries.delete(entries.keys().next().value)
      entries.set(id, pending)
      return pending
    }
  }
}

export async function metrics(projection, filters, threshold) {
  const command = 'history_question_statistics'
  const response = await invokeCommand(command, { widget: { projection, filters, threshold } })
  return unwrapCommandResponse(response, command)
}

const readingAliases = {
  tfng: 'judgement', yng: 'judgement', ynng: 'judgement',
  true_false_not_given: 'judgement', yes_no_not_given: 'judgement',
  matching_headings: 'heading_match', matching_information: 'paragraph_match',
  classification: 'matching', matching_features: 'matching', matching_sentence_endings: 'matching',
  short_answer: 'completion'
}
const listeningAliases = { note_completion: 'notes_completion', diagram_label_completion: 'diagram_completion' }

export function questionGroups(items, activity) {
  const listening = activity === 'listening'
  const labels = listening ? LISTENING_KIND_LABELS : QUESTION_KIND_LABELS
  const groups = new Map()
  for (const item of items) {
    const kind = listening ? listeningAliases[item.kind] || item.kind
      : readingAliases[item.kind] || (item.kind.endsWith('_completion') ? 'completion' : item.kind)
    const label = Object.hasOwn(labels, kind) ? labels[kind] : t('history.unclassified-questions')
    const row = groups.get(kind) || { kind, label }
    for (const [key, value] of Object.entries(item)) {
      if (typeof value === 'number') row[key] = (row[key] || 0) + value
    }
    groups.set(kind, row)
  }
  return [...groups.values()]
}

export function requestFor(widget, filters, today = practiceDay(Date.now())) {
  const { id, activity, days, threshold } = widget
  if (id === 'writing-criteria' || (id === 'writing-radar' && activity === 'writing')) {
    return ['criteria', widget.range || filters.taskType || 'all']
  }
  // A records tab with no active filters and an empty canvas scope share one key.
  const scope = Object.fromEntries(Object.entries(filters).filter(([key, value]) =>
    key !== 'offset' && key !== 'limit' && value != null && value !== ''))
  if (scope.minScore == null && scope.maxScore == null) delete scope.scoreScale
  if (days) {
    const start = addDays(today, 1 - days)
    if (!scope.startDate || start > scope.startDate) scope.startDate = start
    if (!scope.endDate || today < scope.endDate) scope.endDate = today
  }
  if (id === 'practice-rhythm') return ['rhythm', scope]
  if (id === 'review-priority') return ['reviews', scope]
  if (id === 'score-trends' || id === 'recent-performance') {
    const subjects = widget.activities || (scope.activity ? [scope.activity] : Object.keys(ACTIVITIES))
    return ['scores', scope, subjects]
  }
  if (id === 'stability') return ['stability', scope]
  const subject = activity || 'reading'
  const bounds = { startDate: scope.startDate, endDate: scope.endDate, activity: subject }
  if (['revisions', 'slow-revisions', 'edit-time'].includes(id)) return ['revisions', bounds, threshold]
  if (id === 'hours') return ['hours', bounds]
  if (id === 'writing-radar') return ['radar', bounds]
  if (id === 'passages') return ['passages', bounds]
  return ['questions', bounds, threshold]
}

function forActivity(scope, activity) {
  if (!scope.activity || scope.activity === activity) return { ...scope, activity }
  return { activity, startDate: scope.startDate, endDate: scope.endDate }
}

export async function fetchWidget([projection, scope, option], cache) {
  if (projection === 'criteria') return (await getWritingHistoryStatistics(scope)).statistics
  if (projection === 'reviews') {
    const activities = scope.activity ? [scope.activity] : Object.keys(ACTIVITIES)
    return (await Promise.all(activities.map(async activity => {
      const query = { ...scope, activity, scoreScale: ACTIVITIES[activity].score.scale, minScore: scope.minScore ?? 0, limit: 5 }
      return (await listHistory(query)).items.map(toRecord)
    }))).flat()
  }
  if (projection === 'scores') {
    const rows = await Promise.all(option.map(activity => {
      const filters = forActivity(scope, activity)
      return cache.get(['score', filters], () => metrics('scores', filters))
    }))
    return rows.flat().map(row => ({
      activity: row.activity, status: 'completed', score: { value: row.value },
      occurredAt: row.at, total: row.total, isSuite: Boolean(row.suite)
    }))
  }
  return metrics(projection, scope, option)
}
