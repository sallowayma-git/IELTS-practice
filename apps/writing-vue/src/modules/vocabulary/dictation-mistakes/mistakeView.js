// View toggles (word / meaning / wrong spelling) and meaning trimming.
export const MISTAKE_VIEW_KEY = 'vocabulary-dictation-mistake-view'
export const DEFAULT_MISTAKE_VIEW = Object.freeze({ showWord: true, showMeaning: true, showWrong: true })

/** Word and meaning can never both be hidden. */
export function normalizeMistakeView(raw) {
  const view = { ...DEFAULT_MISTAKE_VIEW }
  for (const key of Object.keys(view)) if (typeof raw?.[key] === 'boolean') view[key] = raw[key]
  if (!view.showWord && !view.showMeaning) view.showMeaning = true
  return view
}

export function toggleMistakeView(view, key) {
  const next = { ...view, [key]: !view[key] }
  if (!next.showWord && !next.showMeaning) {
    if (key === 'showWord') next.showMeaning = true
    else if (key === 'showMeaning') next.showWord = true
  }
  return normalizeMistakeView(next)
}

/** First `limit` senses of a definition, joined with a full-width semicolon. */
export function shortMeaning(definition, limit = 2) {
  const senses = String(definition ?? '').split(/[;；\n]+/).map(part => part.trim()).filter(Boolean)
  return senses.slice(0, limit).join('；')
}
