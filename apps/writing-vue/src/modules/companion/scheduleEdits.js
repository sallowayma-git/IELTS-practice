// What Nina changed on the schedule, as the card reads it. Pure: no Vue, no i18n.
const DAY_MINUTES = 1440
const DEFAULT_LENGTH = 30
const FIELDS = ['title', 'dueDate', 'startMinute', 'minutes']

/** The fields an edit moved, with the value before and after. */
export const changedFields = (edit) => FIELDS
  .map((field) => ({ field, from: edit.before[field] ?? null, to: edit.after[field] ?? null }))
  .filter(({ from, to }) => from !== to)

export const endMinute = (start, minutes) => Math.min(start + (minutes || DEFAULT_LENGTH), DAY_MINUTES)

/** The first day the edits put work on: where "view in calendar" opens. */
export const firstDay = (edits, fallback) => edits.map((edit) => edit.kind !== 'abandoned' && edit.after.dueDate).find(Boolean) || fallback

/** Whether the learner has already pressed undo, and what it did. */
export function undoOutcome(edits) {
  const undone = edits.filter((edit) => edit.undo === 'undone').length
  const skipped = edits.filter((edit) => edit.undo === 'skipped').length
  return { decided: undone + skipped > 0, undone, skipped }
}
