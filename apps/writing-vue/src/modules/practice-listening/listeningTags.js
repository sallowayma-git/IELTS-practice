import { t } from '../../i18n/index.js'
/**
 * Chinese labels for the listening surface.
 *
 * The kind vocabulary is fixed by crates/ielts-db::listening::question_kinds
 * (the thirteen seeded suffixes), so labels live in canonical order here and
 * the library never depends on the order a pack happens to list its groups in.
 */

export const LISTENING_KIND_LABELS = Object.freeze({
  get form_completion() { return t('listening.form-completion') },
  get notes_completion() { return t('listening.note-completion') },
  get table_completion() { return t('listening.table-completion') },
  get flow_chart_completion() { return t('listening.flow-chart-completion') },
  get summary_completion() { return t('reading.summary-completion') },
  get sentence_completion() { return t('listening.sentence-completion') },
  get single_choice() { return t('reading.single-choice') },
  get multi_choice() { return t('reading.multiple-choice') },
  get matching() { return t('reading.matching-2') },
  get map_labelling() { return t('listening.map-labelling') },
  get plan_labelling() { return t('listening.plan-labelling') },
  get diagram_completion() { return t('listening.diagram-labelling') },
  get short_answer() { return t('listening.short-answer-questions') }
})

const DIFFICULTY_LABELS = Object.freeze({
  get easy() { return t('reading.easy') },
  get medium() { return t('reading.medium-2') },
  get hard() { return t('reading.hard') }
})

const FREQUENCY_LABELS = Object.freeze({
  get high() { return t('reading.high-frequency') },
  get medium() { return t('reading.medium-frequency') },
  get low() { return t('reading.low-frequency') }
})

export function listeningKindLabel(kind) {
  const key = String(kind || '').trim()
  return LISTENING_KIND_LABELS[key] || key || t('listening.questions-2')
}

/** Stable kind tags for an asset index entry (canonical order, unknowns dropped). */
export function listeningKindTags(asset) {
  const kinds = Array.isArray(asset?.questionKinds) ? asset.questionKinds : []
  return Object.keys(LISTENING_KIND_LABELS)
    .filter((key) => kinds.includes(key))
    .map((key) => ({ key, label: LISTENING_KIND_LABELS[key] }))
}

export function difficultyLabel(value) {
  const key = String(value || '').trim().toLowerCase()
  return DIFFICULTY_LABELS[key] || key || ''
}

export function frequencyLabel(value) {
  const key = String(value || '').trim().toLowerCase()
  return FREQUENCY_LABELS[key] || key || ''
}

export function sectionLabel(section) {
  const number = Number(section)
  return Number.isFinite(number) && number > 0 ? t('listening.part', { p0: (number) }) : t('listening.questions-2')
}

export function formatAnswerValue(value) {
  if (Array.isArray(value)) {
    return value.map((entry) => String(entry ?? '').trim()).filter(Boolean).join(' / ')
  }
  return String(value ?? '').trim()
}
