import { t } from '../../i18n/index.js'

// Unknown labels from a newer pack or an old report remain readable.
export function expressionLabel(field, value) {
  const key = 'expressions.' + field + '.' + value
  const label = t(key)
  return label === key ? value : label
}

export function expressionTitle(row) {
  // A supplied title is learner or course content, even if it is identical
  // to an old fallback label.
  if (row.title) return row.title
  return t(row.source === 'writing' ? 'expressions.writing-review' : 'expressions.source.vocabulary')
}
