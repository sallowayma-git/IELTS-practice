// What the device-sync card shows for the review list. Pure: the card only renders it.

/** Quiet by default: one line per thing that waits for the learner. */
export function countNotes(counts) {
  const c = counts ?? {}
  return [
    { id: 'requests', n: c.requests ?? 0, review: true },
    { id: 'copies', n: c.copies ?? 0, review: true },
    { id: 'drafts', n: c.drafts ?? 0, review: false },
    { id: 'submissions', n: c.submissions ?? 0, review: false },
    { id: 'removed', n: c.removed ?? 0, review: true }
  ].filter(note => note.n > 0)
}

/** A deletion request names its target in its key: `x:a:<id>` or `x:f:<flag>`. */
export function typeKey(item) {
  if (item.type !== 'removal') return `sync.type.${item.type}`
  return item.key.startsWith('x:f:') ? 'sync.type.favorite' : 'sync.type.practice'
}

/** The buttons of one row, and the reason when a copy has none. */
export function itemActions(item) {
  if (item.kind === 'request') return { actions: ['delete', 'keep'], note: null }
  if (item.kind === 'removed') return { actions: ['request'], note: null }
  if (item.restore === 'live') return { actions: ['restore'], note: null }
  if (item.restore === 'text') return { actions: ['text'], note: null }
  return { actions: [], note: 'sync.noRestore' }
}

/** The title, unless the host had nothing better than the raw key. */
export function titleOf(item) {
  return item.title && item.title !== item.key ? item.title : ''
}

/** The host stores UTC as `YYYY-MM-DD HH:MM:SS`; own removals have no date. */
export function savedDate(value, format = date => date.toLocaleString()) {
  if (!value) return ''
  const date = new Date(`${value.replace(' ', 'T')}Z`)
  return Number.isFinite(date.getTime()) ? format(date) : ''
}
