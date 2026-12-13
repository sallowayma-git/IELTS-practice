import { t, formatUiDate, uiLocale } from '../../i18n/index.js'
import { QUESTION_KIND_LABELS } from '../practice-reading/readingTags.js'
import { LISTENING_KIND_LABELS } from '../practice-listening/listeningTags.js'

export const UNCATEGORIZED = 'uncategorized'
export const UNKNOWN_KIND = 'unknown'
export const SUBJECTS = { get reading() { return t('reading.reading') }, get listening() { return t('history.listening') } }
const READING_VARIANT_LABELS = Object.freeze({
  get true_false_not_given() { return t('history.true-false-not-given') },
  get yes_no_not_given() { return t('history.yes-no-not-given') },
  get multiple_choice() { return t('reading.multiple-choice') },
  get classification() { return t('history.categorisation') }
})
export const unverifiedVersionNotice = () => t('history.the-original-version-could-not-be')

export function occurrenceKey(occurrence) {
  return JSON.stringify([occurrence.attemptId, occurrence.questionId])
}

function questionKey(occurrence) {
  const version = occurrence.assetFingerprint
    ? ['fingerprint', occurrence.assetFingerprint]
    : ['revision', occurrence.assetRevision ?? null]
  return JSON.stringify([occurrence.activity, occurrence.assetId, version, occurrence.questionId])
}

function occurredAt(value) {
  if (typeof value !== 'string' || !value) return null
  const timestamp = /^\d{4}-\d{2}-\d{2} \d{2}:\d{2}:\d{2}(?:\.\d+)?$/.test(value)
    ? `${value.replace(' ', 'T')}Z`
    : value
  const date = new Date(timestamp)
  return Number.isFinite(date.getTime()) ? date : null
}

function localDay(date) {
  if (!date) return ''
  const pad = value => String(value).padStart(2, '0')
  return `${date.getFullYear()}-${pad(date.getMonth() + 1)}-${pad(date.getDate())}`
}

export function formatMistakeTime(value) {
  return formatUiDate(occurredAt(value), { dateStyle: 'medium', timeStyle: 'medium' }) || t('history.unknown-time-2')
}

export function kindKey(occurrence) {
  return `${occurrence.activity}:${occurrence.questionKind || UNKNOWN_KIND}`
}

export function kindLabel(occurrence) {
  const kind = occurrence.questionKind
  if (!kind || kind === UNKNOWN_KIND) return t('history.unknown-question-type')
  if (Object.hasOwn(QUESTION_KIND_LABELS, kind) && occurrence.activity === 'reading') return QUESTION_KIND_LABELS[kind]
  if (Object.hasOwn(LISTENING_KIND_LABELS, kind)) return LISTENING_KIND_LABELS[kind]
  return Object.hasOwn(READING_VARIANT_LABELS, kind) ? READING_VARIANT_LABELS[kind] : kind
}

export function questionLabel(occurrence, detail) {
  const label = detail?.questionLabel || occurrence.questionLabel
  return label ? t('listening.question-2', { p0: (label) }) : t('history.question', { p0: (occurrence.questionId) })
}

function reasonKeys(occurrence, reasons) {
  const ids = [...new Set(occurrence.reasonIds.filter(id => reasons.has(id)))]
  return ids.length ? ids : [UNCATEGORIZED]
}

export function mistakeScope(occurrences, reasons, filters, { byOccurrence = false } = {}) {
  const groups = new Map()
  const kinds = new Map()
  const seen = new Set()
  const sorted = occurrences.map(occurrence => ({ occurrence, date: occurredAt(occurrence.completedAt) }))
    .sort((a, b) => (b.date?.getTime() ?? -Infinity) - (a.date?.getTime() ?? -Infinity)
      || String(b.occurrence.attemptId).localeCompare(String(a.occurrence.attemptId)))

  for (const { occurrence, date } of sorted) {
    const eventKey = occurrenceKey(occurrence)
    if (seen.has(eventKey)) continue
    seen.add(eventKey)

    if (filters.activity && filters.activity !== occurrence.activity) continue
    const day = localDay(date)
    if (filters.start && (!day || day < filters.start)) continue
    if (filters.end && (!day || day > filters.end)) continue

    const kind = kindKey(occurrence)
    kinds.set(kind, kindLabel(occurrence))
    if (filters.kind && filters.kind !== kind) continue
    const key = byOccurrence ? eventKey : questionKey(occurrence)

    if (!groups.has(key)) groups.set(key, { key, current: occurrence, attempts: [] })
    groups.get(key).attempts.push(occurrence)
  }

  const rows = [...groups.values()]
  const counts = new Map([[UNCATEGORIZED, 0], ...[...reasons.keys()].map(id => [id, 0])])
  for (const row of rows) {
    for (const id of reasonKeys(row.current, reasons)) counts.set(id, counts.get(id) + 1)
  }

  return {
    total: rows.length,
    kinds: [...kinds].sort((a, b) => a[1].localeCompare(b[1], uiLocale.value)),
    categories: [...counts].map(([id, count]) => ({
      id, label: reasons.get(id) || t('history.uncategorised'), count, ratio: rows.length ? count / rows.length : 0
    })).sort((a, b) => b.count - a.count),
    attempts: rows.reduce((total, row) => total + row.attempts.length, 0),
    rows: filters.reason ? rows.filter(row => reasonKeys(row.current, reasons).includes(filters.reason)) : rows
  }
}

export function answerText(value) {
  if (Array.isArray(value)) return value.map(answerText).filter(Boolean).join(' / ')
  if (value && typeof value === 'object') return JSON.stringify(value)
  return value == null ? '' : String(value)
}

const markdownText = value => String(value || '').replace(/[\\`*_\[\]<>#|]/g, '\\$&')

export function mistakeMaterialStatus(detail) {
  return detail?.missingKey ? t(detail.missingKey) : detail?.missing || ''
}

export function mistakeMarkdown(entries, { heading = t('history.mistake-book'), now = new Date() } = {}) {
  const lines = [`# ${heading}`, '', t('history.copied-at', { p0: (formatUiDate(now, { dateStyle: 'medium', timeStyle: 'medium' })) }), t('history.number-of-questions', { p0: (entries.length) }), '']
  for (const { occurrence, detail = {}, reason, count } of entries) {
    const write = (label, value) => {
      const text = markdownText(answerText(value).trim())
      if (text) lines.push(t('history.markdown-field', { label, value: text.replace(/\r?\n/g, '\n  ') }))
    }
    lines.push(`## ${markdownText(occurrence.title || t('history.unknown-passage'))} · ${markdownText(questionLabel(occurrence, detail))}`, '')
    write(t('history.subject'), SUBJECTS[occurrence.activity] || occurrence.activity)
    write(t('history.question-type'), kindLabel(occurrence))
    write(t('history.answered-at'), formatMistakeTime(occurrence.completedAt))
    write(t('history.wrong-answers-in-this-range'), count)
    if (detail.versionUnverified) write(t('history.source-version'), unverifiedVersionNotice())
    write(t('history.original-instructions'), detail.instructions)
    write(t('reading.question-prompt'), detail.stem)
    for (const option of detail.options || []) write(option.label || t('history.options'), option.text)
    write(t('history.your-answer'), answerText(occurrence.answer).trim() || t('reading.unanswered'))
    write(t('reading.correct-answer'), answerText(detail.correctAnswer).trim() || t('history.not-provided-by-the-source'))
    for (const item of detail.listeningEvidence?.answers || []) {
      if (item.phonetic) write(t('history.pronunciation', { p0: (item.answer) }), item.phonetic)
    }
    for (const sentence of detail.listeningEvidence?.sentences || []) write(t('history.original-listening-sentence'), sentence.text)
    write(t('history.source-explanation'), detail.explanation)
    write(t('reading.reason'), reason)
    write(t('history.question-note'), occurrence.note)
    write(t('history.passage-note'), detail.passageNote)
    write(t('history.material-status'), mistakeMaterialStatus(detail))
    lines.push('')
  }
  return lines.join('\n')
}

export function beginMistakeClipboardWrite(markdown, clipboard = globalThis.navigator?.clipboard, Item = globalThis.ClipboardItem) {
  if (typeof clipboard?.write !== 'function' || typeof Item !== 'function') return null
  const text = markdown.then(value => new Blob([value], { type: 'text/plain' }))
  // Some webviews reject on construction instead of consuming the promised payload.
  void text.catch(() => {})
  try {
    return clipboard.write([new Item({ 'text/plain': text })]).then(() => true, () => false)
  } catch {
    return null
  }
}
