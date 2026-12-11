import { t, formatUiDate } from '../../i18n/index.js'
import { APP_SLUG } from '../../config/branding.js'
import { formatDuration, formatOccurredAt } from './records.js'

/**
 * Markdown export of normalized history records (any mix of activities).
 * Per-activity extras come from `record.meta`, never from the activity name.
 */
export function buildHistoryMarkdown(records, { scopeLabel = t('history.all'), now = new Date() } = {}) {
  const lines = [
    t('history.practice-records-2', { p0: (scopeLabel) }),
    '',
    t('history.exported-at', { p0: (formatUiDate(now, { dateStyle: 'medium', timeStyle: 'medium' })) }),
    t('history.record-count', { p0: (records.length) }),
    ''
  ]
  records.forEach((record, index) => {
    lines.push(
      `## ${index + 1}. ${record.title || t('history.untitled')}`,
      '',
      t('history.type', { p0: (record.subtitle) }),
      t('history.submitted', { p0: (formatOccurredAt(record.occurredAt) || t('history.unknown-time-2')) }),
      t('history.time-spent', { p0: (formatDuration(record.durationSec)) }),
      `- ${record.score.label || t('history.score')}: ${record.score.display}`
    )
    for (const [label, value] of record.meta) {
      if (value) lines.push(`- ${label}: ${value}`)
    }
    lines.push('')
  })
  return lines.join('\n')
}

export function markdownFilename(scopeKey, now = new Date()) {
  return `${APP_SLUG}-history-${scopeKey || 'all'}-${now.toISOString().slice(0, 10)}.md`
}
