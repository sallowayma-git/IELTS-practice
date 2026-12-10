import { t } from '../../i18n/index.js'
/** Pure helpers for presenting the vocabulary answer trace. */

const recognitionLabels = () => [t('vocabulary.again'), t('vocabulary.hard'), t('vocabulary.good'), t('vocabulary.easy')]

export function gradeLabel(grade) {
  return recognitionLabels()[grade] ?? ''
}

const pad = value => String(value).padStart(2, '0')
const clock = date => `${pad(date.getHours())}:${pad(date.getMinutes())}`
const dayStart = date => new Date(date.getFullYear(), date.getMonth(), date.getDate()).getTime()

/** 今天 HH:mm / 昨天 HH:mm / N 天前 (up to a week) / YYYY-MM-DD. */
export function relativeTime(iso, now = new Date()) {
  const date = new Date(iso)
  if (!Number.isFinite(date.getTime())) return ''
  const days = Math.round((dayStart(now) - dayStart(date)) / 86400000)
  if (days <= 0) return t('vocabulary.today', { p0: (clock(date)) })
  if (days === 1) return t('vocabulary.yesterday', { p0: (clock(date)) })
  if (days < 7) return t('vocabulary.days-ago', { p0: (days) })
  return `${date.getFullYear()}-${pad(date.getMonth() + 1)}-${pad(date.getDate())}`
}

export function spellingDetail(record) {
  const base = record.skipped ? t('vocabulary.skip-spelling') : record.spellingAnswer || ''
  const misses = record.spellingMisses > 0 ? t('vocabulary.mistakes', { p0: (record.spellingMisses) }) : ''
  return [base, misses].filter(Boolean).join(' · ')
}

/** Most recent record that is not the answer just given (records are newest first). */
export function previousAnswer(records, currentId) {
  return records.find(record => record.id !== currentId) ?? null
}

export function previousAnswerLine(records, currentId, now = new Date()) {
  const record = previousAnswer(records, currentId)
  if (!record) return ''
  return t('vocabulary.last-review-2', { p0: (gradeLabel(record.recognition)), p1: (relativeTime(record.answeredAt, now)) })
}
