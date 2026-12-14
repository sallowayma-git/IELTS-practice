import { t } from '../../i18n/index.js'
import { daysUntilDue } from './memoryModel.js'

/** Label keys for the memory bins; `new` is a word with no review yet. */
export const BIN_LABEL_KEYS = Object.freeze({
  new: 'vocabulary.new',
  0: 'vocabulary.again',
  1: 'vocabulary.hard',
  2: 'vocabulary.good',
  3: 'vocabulary.easy'
})

export const binLabel = bin => t(BIN_LABEL_KEYS[bin])

/** When a review falls due, counted in local days. */
export function dueText(review, now = Date.now()) {
  const days = daysUntilDue(review, now)
  if (days > 0) return t('memory.due-in-later', { n: days })
  return days === 0 ? t('memory.due-in-today') : t('memory.due-in-overdue', { n: -days })
}
