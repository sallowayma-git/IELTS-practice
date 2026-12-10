import { t } from '../i18n/index.js'
const TASK1_CATEGORY_OPTIONS = Object.freeze([
  Object.freeze({ value: 'bar_chart', get label() { return t('writing.bar-chart') } }),
  Object.freeze({ value: 'pie_chart', get label() { return t('writing.pie-chart') } }),
  Object.freeze({ value: 'line_chart', get label() { return t('writing.line-graph') } }),
  Object.freeze({ value: 'flow_chart', get label() { return t('writing.flow-chart') } }),
  Object.freeze({ value: 'map', get label() { return t('writing.map') } }),
  Object.freeze({ value: 'table', get label() { return t('writing.table') } }),
  Object.freeze({ value: 'process', get label() { return t('writing.process') } }),
  Object.freeze({ value: 'mixed', get label() { return t('writing.mixed-charts') } }),
  Object.freeze({ value: 'idictation_academic', get label() { return t('writing.idictation-cambridge-academic') } }),
  Object.freeze({ value: 'idictation_jijing', get label() { return t('writing.idictation-recent-exam-topics') } })
])

const TASK2_CATEGORY_OPTIONS = Object.freeze([
  Object.freeze({ value: 'education', get label() { return t('writing.education') } }),
  Object.freeze({ value: 'technology', get label() { return t('writing.technology') } }),
  Object.freeze({ value: 'society', get label() { return t('writing.society') } }),
  Object.freeze({ value: 'environment', get label() { return t('writing.environment') } }),
  Object.freeze({ value: 'health', get label() { return t('writing.health') } }),
  Object.freeze({ value: 'culture', get label() { return t('writing.culture') } }),
  Object.freeze({ value: 'government', get label() { return t('writing.government') } }),
  Object.freeze({ value: 'economy', get label() { return t('writing.economy') } }),
  Object.freeze({ value: 'idictation_academic', get label() { return t('writing.idictation-cambridge-academic') } }),
  Object.freeze({ value: 'idictation_jijing', get label() { return t('writing.idictation-recent-exam-topics') } }),
  Object.freeze({ value: 'idictation_general', get label() { return t('writing.idictation-cambridge-general-training') } })
])

export const WRITING_CATEGORY_OPTIONS = Object.freeze({
  task1: TASK1_CATEGORY_OPTIONS,
  task2: TASK2_CATEGORY_OPTIONS
})

const labels = Object.fromEntries(
  [...TASK1_CATEGORY_OPTIONS, ...TASK2_CATEGORY_OPTIONS].map((option) => [
    option.value, { enumerable: true, get: () => option.label }
  ])
)
export const WRITING_CATEGORY_LABELS = Object.freeze(Object.defineProperties({}, labels))

export function getWritingCategoryOptions(taskType) {
  return WRITING_CATEGORY_OPTIONS[taskType] || []
}

export function normalizeWritingCategory(taskType, category) {
  if (!category) return ''
  const nextCategory = String(category)
  return getWritingCategoryOptions(taskType).some((item) => item.value === nextCategory)
    ? nextCategory
    : ''
}

export function getWritingCategoryLabel(category) {
  return WRITING_CATEGORY_LABELS[category] || category
}
