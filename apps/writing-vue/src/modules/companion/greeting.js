import { t } from '@/i18n/index.js'

// The backend sends facts and ids; the words come from the UI locale.
const PERIODS = {
  morning: 'companion.period-morning',
  noon: 'companion.period-noon',
  afternoon: 'companion.period-afternoon',
  evening: 'companion.period-evening'
}
const TOPICS = {
  fresh: 'companion.topic-fresh',
  stuck: 'companion.topic-stuck',
  start: 'companion.topic-start',
  review: 'companion.topic-review',
  ask: 'companion.topic-ask'
}
const SUGGESTIONS = {
  start: 'companion.suggest-start',
  scoring: 'companion.suggest-scoring',
  howto: 'companion.suggest-howto',
  mistakes: 'companion.suggest-mistakes',
  countdown: 'companion.suggest-countdown',
  writing: 'companion.suggest-writing',
  locate: 'companion.suggest-locate',
  task2: 'companion.suggest-task2',
  week: 'companion.suggest-week'
}

/** Plain strings pass through, so a profile shaped before the UI owned the words still shows. */
export function greetingText(greeting, name) {
  if (typeof greeting === 'string') return greeting
  const period = PERIODS[greeting?.period]
  const topic = TOPICS[greeting?.topic]
  if (!period || !topic) return ''
  const nickname = greeting.nickname
  return t(nickname ? 'companion.greeting-named' : 'companion.greeting', {
    period: t(period), nickname, name, topic: t(topic)
  })
}

export function suggestionText(suggestion) {
  if (typeof suggestion === 'string') return suggestion
  const key = SUGGESTIONS[suggestion?.id]
  return key ? t(key, { days: suggestion.days ?? 0 }) : ''
}
