import { t } from '../../i18n/index.js'
import { GRADE } from './vocabSessionCore.js'
import { gradeLabel } from './vocabAnswerHistory.js'

const REASONS = {
  peek: () => t('vocabulary.fb-peeked'),
  spelling: misses => t('vocabulary.fb-misses', { count: misses }),
  skip: () => t('vocabulary.fb-skipped'),
  mistaken: () => t('vocabulary.fb-mistaken')
}

/** Which grade the first answer counted as and, only when it was lowered, why. */
export function verdictLine(result, misses) {
  const grade = gradeLabel(GRADE[result.grade])
  if (!result.reasons.length) return t('vocabulary.fb-counted-plain', { grade })
  const parts = result.reasons.map(key => REASONS[key](misses))
  const self = t('vocabulary.fb-self', { grade: gradeLabel(GRADE[result.self]) })
  return [self, ...parts, t('vocabulary.fb-counted', { grade })].join('，')
}

/** How the interval moved after the first answer of the day. */
export function scheduleLine(previous, review, scheduled) {
  if (scheduled === false) return t('vocabulary.sched-not-changed')
  const days = Math.round(review.intervalDays)
  if (days <= 1) return t('vocabulary.sched-tomorrow')
  if (!previous) return t('vocabulary.sched-first', { days })
  const before = Math.round(previous.intervalDays)
  if (before === days) return t('vocabulary.sched-same', { days })
  return t(days < before ? 'vocabulary.sched-shorter' : 'vocabulary.sched-longer', { from: before, to: days })
}
