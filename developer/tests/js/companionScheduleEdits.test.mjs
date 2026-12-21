import assert from 'node:assert/strict'
import test from 'node:test'
import { applyStreamEvent, emptyDraft } from '../../../apps/writing-vue/src/modules/companion/stream.js'
import { changedFields, endMinute, firstDay, undoOutcome } from '../../../apps/writing-vue/src/modules/companion/scheduleEdits.js'

const added = { taskId: 'a', kind: 'added', title: '读', before: {}, after: { dueDate: '2026-12-14', startMinute: 840, minutes: 60 } }
const moved = { taskId: 'b', kind: 'changed', title: '写', before: { dueDate: '2026-12-15', startMinute: 840 }, after: { dueDate: '2026-12-15', startMinute: 960 } }

test('a changed edit lists only the fields it moved', () => {
  assert.deepEqual(changedFields(moved), [{ field: 'startMinute', from: 840, to: 960 }])
  assert.deepEqual(changedFields({ ...moved, before: { startMinute: null }, after: { startMinute: 600 } })[0], { field: 'startMinute', from: null, to: 600 })
})

test('an unset length is drawn as 30 minutes and never past midnight', () => {
  assert.equal(endMinute(840, 60), 900)
  assert.equal(endMinute(840, null), 870)
  assert.equal(endMinute(1430, 60), 1440)
})

test('the calendar opens on the first day the edits put work on', () => {
  assert.equal(firstDay([{ kind: 'abandoned', after: { status: 'abandoned' } }, added], '2026-12-13'), '2026-12-14')
  assert.equal(firstDay([moved], '2026-12-13'), '2026-12-15')
  assert.equal(firstDay([], '2026-12-13'), '2026-12-13')
})

test('undo is decided once any edit says what happened', () => {
  assert.deepEqual(undoOutcome([added, moved]), { decided: false, undone: 0, skipped: 0 })
  assert.deepEqual(undoOutcome([{ ...added, undo: 'undone' }, { ...moved, undo: 'skipped' }]), { decided: true, undone: 1, skipped: 1 })
})

test('the live draft keeps the edits the stream reports', () => {
  const draft = applyStreamEvent(emptyDraft(), { event: 'scheduleEdits', data: { edits: [added] } })
  assert.deepEqual(draft.scheduleEdits, [added])
  assert.deepEqual(emptyDraft().scheduleEdits, [])
})

test('a split goal update replaces the card and leaves the schedule intact', () => {
  const draft = applyStreamEvent(emptyDraft(), { event: 'scheduleEdits', data: { edits: [added] } })
  const edit = { before: { targetBand: null }, after: { targetBand: 7 } }
  applyStreamEvent(draft, { event: 'goalEdit', data: { edit } })
  assert.deepEqual(draft.goalEdit, edit)
  const both = { before: { ...edit.before, examDate: null }, after: { ...edit.after, examDate: '2099-03-20' } }
  applyStreamEvent(draft, { event: 'goalEdit', data: { edit: both } })
  assert.deepEqual(draft.goalEdit, both)
  assert.deepEqual(draft.scheduleEdits, [added])
  assert.equal(emptyDraft().goalEdit, null)
})
