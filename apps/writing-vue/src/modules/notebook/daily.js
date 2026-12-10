import { t, formatUiNumber } from '../../i18n/index.js'
import { formatSkillKey } from '../learner/labels.js'
import { listeningKindLabel } from '../practice-listening/listeningTags.js'

const subjects = { get reading() { return t('notebook.reading') }, get listening() { return t('notebook.listening') }, get writing() { return t('notebook.writing') } }
const unit = { get reading() { return t('notebook.reading-sessions') }, get listening() { return t('notebook.listening-sessions') }, get writing() { return t('notebook.essays') } }
const number = (value) => formatUiNumber(value, { maximumFractionDigits: 2 })
const criteria = {
  get taskResponse() { return t('notebook.before-drafting-write-a-sentence-that-directly') },
  get coherence() { return t('notebook.choose-one-body-paragraph-and-make-its') },
  get lexical() { return t('notebook.choose-one-body-paragraph-and-replace-vague') },
  get grammar() { return t('notebook.look-at-your-longest-sentence-and-identify') }
}

export function dailyReviewOf(facts) {
  const review = facts?.dailyReview
  return review?.version === 1 && Array.isArray(review.findings) ? review : null
}

export function dailySubject(finding) {
  return subjects[finding.activity]
}

export function dailyCount(finding) {
  return `${finding.count} ${unit[finding.activity]}`
}

export function dailyTitle(finding) {
  if (!finding) return t('notebook.no-practice-recorded-that-day')
  if (finding.route === 'repeat') return finding.recovered ? t('notebook.you-corrected-questions-you-missed-last-time') : t('notebook.review-the-result-of-your-next-attempt')
  if (finding.route === 'today') return t('notebook.compare-the-two-sessions-from-that-day', { p0: (dailySubject(finding)) })
  if (finding.route === 'previous') return t('notebook.compare-with-your-previous-session', { p0: (dailySubject(finding)) })
  if (finding.route === 'structure') return t('notebook.review-the-breakdown-of-practice', { p0: (dailySubject(finding)) })
  return t('notebook.you-completed-that-day', { p0: (dailyCount(finding)) })
}

function shortDate(day) {
  const [month, date] = day.split('-').slice(1).map(Number)
  return t('notebook.message-2', { p0: (month), p1: (date) })
}

export function dailyResultText(result) {
  if (result.kind === 'band') return `Band ${number(result.value)}`
  if (result.kind === 'volume') return t('notebook.sessions', { p0: (result.value) })
  const score = result.total > 0 ? `${number(result.correct)} / ${number(result.total)}` : t('notebook.no-scored-answers')
  return result.unanswered > 0 ? t('notebook.unanswered', { p0: (score), p1: (result.unanswered) }) : score
}

export function dailyFindingText(finding) {
  if (finding.recovered > 0) return t('notebook.this-time-you-answered-questions-correctly-that', { p0: (finding.recovered) })
  const [first, second] = finding.points
  if (finding.route === 'structure') {
    if (first?.result.kind === 'volume') return t('notebook.you-worked-with-several-kinds-of-reading')
    return finding.focusLabel ? t('notebook.review-each-part-of-this-practice', { p0: (finding.focusLabel) }) : t('notebook.you-completed-that-day-2', { p0: (dailyCount(finding)) })
  }
  if (second) {
    const sameDay = first.day === second.day
    const when = sameDay ? t('notebook.on-the-same-day') : t('notebook.compared-with', { p0: (shortDate(first.day)) })
    const subject = finding.focusLabel || dailySubject(finding)
    if (first.result.kind === 'band' && Math.abs(first.result.value - second.result.value) < 0.5) {
      return t('notebook.the-two-scores-were-close', { p0: (when), p1: (subject) })
    }
    return t('notebook.you-can-review-both-results-here', { p0: (when), p1: (subject) })
  }
  if (!first && finding.activity === 'writing') return t('notebook.the-essay-was-submitted-there-is-no')
  const focus = finding.focusLabel ? `（${finding.focusLabel}）` : ''
  const result = first ? `，${dailyResultText(first.result)}` : ''
  return t('notebook.you-completed-that-day-3', { p0: (dailyCount(finding)), p1: (focus), p2: (result) })
}

export function dailyChart(finding) {
  if (finding.points.length < 2 || finding.route === 'record') return null
  const kind = finding.points[0].result.kind
  const structure = finding.route === 'structure'
  const maximum = kind === 'volume' ? Math.max(1, ...finding.points.map(point => point.result.value)) : 9
  const sameDay = finding.points.every(point => point.day === finding.points[0].day)
  return {
    kind,
    label: kind === 'questions' ? t('notebook.scores-and-unanswered-questions') : kind === 'band' ? t('notebook.scores-for-both-essays') : t('notebook.practice-sessions-by-section'),
    rows: finding.points.map((point, index) => ({
      label: structure ? point.label : sameDay ? (index === 0 ? t('notebook.earlier-attempt') : t('notebook.later-attempt')) : shortDate(point.day),
      title: structure ? '' : point.label,
      text: dailyResultText(point.result),
      share: kind === 'questions'
        ? (point.result.total > 0 ? point.result.correct / point.result.total : 0)
        : point.result.value / maximum
    }))
  }
}

export function dailyNextStep(finding) {
  if (finding.nextStep?.kind === 'writingCriterion') return criteria[finding.nextStep.value] || ''
  if (finding.nextStep?.kind === 'questionType') {
    const kind = finding.nextStep.value
    const label = finding.activity === 'listening'
      ? listeningKindLabel(kind)
      : formatSkillKey(`reading.${kind}`).split('·').at(-1)?.trim()
    return label ? t('notebook.next-time-review-and-identify-the-evidence', { p0: (label) }) : ''
  }
  return ''
}
