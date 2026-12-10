import { t } from '../../i18n/index.js'
/**
 * Pointer/keyboard-neutral selection state for legacy reading drag/drop.
 * DOM adapters decide what is an option or target; this controller owns the
 * single selected option and guarantees every read-only mode stays inert.
 */
export function createDragSelectionController(options = {}) {
  let selected = null

  const status = (message) => {
    if (typeof options.onStatus === 'function') options.onStatus(message)
  }
  const changed = () => {
    if (typeof options.onChange === 'function') options.onChange(selected)
  }
  const isReadOnly = () => Boolean(options.isReadOnly?.() || options.isReview?.())
  const readOnlyMessage = () => options.readOnlyMessage
    || (options.isReview ? t('reading.review-is-read-only-answers-are') : t('reading.answers-are-locked-in-this-mode'))

  function getSelected() {
    return selected ? { ...selected } : null
  }

  function clear(message = '') {
    selected = null
    changed()
    if (message) status(message)
  }

  function select(payload) {
    if (isReadOnly()) {
      status(readOnlyMessage())
      return false
    }
    const value = String(payload?.value || '').trim()
    if (!value) return false
    if (selected?.value === value && selected?.sourceQuestionId === String(payload?.sourceQuestionId || '')
      && (selected?.groupId || '') === String(payload?.groupId || '')) {
      clear(t('reading.selection-cancelled'))
      return false
    }
    selected = {
      value,
      label: String(payload?.label || value).trim() || value,
      sourceQuestionId: String(payload?.sourceQuestionId || '').trim(),
      ...(payload?.groupId ? { groupId: String(payload.groupId) } : {})
    }
    changed()
    status(t('reading.selected-choose-where-to-place-it', { p0: (selected.label) }))
    return true
  }

  function place(questionId, assign) {
    if (isReadOnly()) {
      status(readOnlyMessage())
      return false
    }
    if (!selected) {
      status(t('reading.select-an-option-first'))
      return false
    }
    const accepted = assign?.(String(questionId || '').trim(), getSelected())
    if (accepted === false) return false
    const label = selected.label
    clear(t('reading.placed-in-the-selected-position', { p0: (label) }))
    return true
  }

  function activateKey(key, activate) {
    if (isReadOnly()) return false
    if (key === 'Escape') {
      clear(t('reading.selection-cancelled'))
      return true
    }
    if (key !== 'Enter' && key !== ' ' && key !== 'Spacebar') return false
    activate?.()
    return true
  }

  return { getSelected, clear, select, place, activateKey }
}

export default createDragSelectionController
