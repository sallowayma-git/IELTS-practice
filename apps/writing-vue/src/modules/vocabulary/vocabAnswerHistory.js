/** Pure helpers for presenting the vocabulary answer trace. */

const RECOGNITION_LABELS = ['不认识', '模糊', '认识', '很熟']

export function gradeLabel(grade) {
  return RECOGNITION_LABELS[grade] ?? ''
}

const pad = value => String(value).padStart(2, '0')
const clock = date => `${pad(date.getHours())}:${pad(date.getMinutes())}`
const dayStart = date => new Date(date.getFullYear(), date.getMonth(), date.getDate()).getTime()

/** 今天 HH:mm / 昨天 HH:mm / N 天前 (up to a week) / YYYY-MM-DD. */
export function relativeTime(iso, now = new Date()) {
  const date = new Date(iso)
  if (!Number.isFinite(date.getTime())) return ''
  const days = Math.round((dayStart(now) - dayStart(date)) / 86400000)
  if (days <= 0) return `今天 ${clock(date)}`
  if (days === 1) return `昨天 ${clock(date)}`
  if (days < 7) return `${days} 天前`
  return `${date.getFullYear()}-${pad(date.getMonth() + 1)}-${pad(date.getDate())}`
}

export function spellingDetail(record) {
  const base = record.skipped ? '跳过拼写' : record.spellingAnswer || ''
  const misses = record.spellingMisses > 0 ? `错 ${record.spellingMisses} 次` : ''
  return [base, misses].filter(Boolean).join(' · ')
}

/** Most recent record that is not the answer just given (records are newest first). */
export function previousAnswer(records, currentId) {
  return records.find(record => record.id !== currentId) ?? null
}

export function previousAnswerLine(records, currentId, now = new Date()) {
  const record = previousAnswer(records, currentId)
  if (!record) return ''
  return `上次：${gradeLabel(record.recognition)} · ${relativeTime(record.answeredAt, now)}`
}
