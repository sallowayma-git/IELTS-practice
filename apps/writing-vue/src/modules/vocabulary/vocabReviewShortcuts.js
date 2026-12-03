export const DEFAULT_VOCAB_SHORTCUTS = Object.freeze({ easy: '1', good: '2', hard: '3', wrong: '4' })
export const VOCAB_SHORTCUT_KEYS = Object.freeze([...('0123456789ABCDEGHIJKLMNOPQRSTUVWXYZ')])

/** F reveals the meaning and cannot also submit a recognition grade. */
export function normalizeVocabShortcuts(value) {
  const normalized = Object.fromEntries(Object.keys(DEFAULT_VOCAB_SHORTCUTS).map(rating => [
    rating,
    String(value?.[rating] ?? DEFAULT_VOCAB_SHORTCUTS[rating]).trim().toUpperCase()
  ]))
  const keys = Object.values(normalized)
  if (!keys.every(key => VOCAB_SHORTCUT_KEYS.includes(key)) || new Set(keys).size !== keys.length) return null
  return normalized
}
