import { t, formatUiDate } from '@/i18n/index.js'
import { coachDisplayName } from '@/modules/companion/coach-name.js'
import { daysBetween } from './checklistCore.js'

export function dayText(day, today) {
  const near = { '-1': 'checklist.yesterday', 0: 'checklist.today', 1: 'checklist.tomorrow' }[daysBetween(today, day)]
  if (near) return t(near)
  const sameYear = day.slice(0, 4) === today.slice(0, 4)
  return formatUiDate(`${day}T12:00:00`, { year: sameYear ? undefined : 'numeric', month: 'short', day: 'numeric' })
}

export function lateText(day, today) {
  const days = daysBetween(day, today)
  return days > 0 ? t('checklist.overdue-days', { date: dayText(day, today), days }) : dayText(day, today)
}

/** How a closed task was closed. */
export function receiptText(task) {
  if (task.status === 'abandoned') return t('checklist.abandoned')
  if (!task.automatic) return t('checklist.receipt-manual')
  const { correct, total, band } = task.receipt || {}
  if (band != null) return t('checklist.receipt-band', { band })
  return total ? t('checklist.receipt-score', { correct, total }) : t('checklist.receipt-submitted')
}

export function originText(task) {
  if (task.origin === 'rule') return t('checklist.origin-rule')
  return task.origin === 'nina' ? t('checklist.origin-nina', { name: coachDisplayName() }) : ''
}
