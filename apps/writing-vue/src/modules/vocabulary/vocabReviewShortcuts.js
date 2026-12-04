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

export function migrateLegacyVocabShortcuts(value) {
  const used = ['easy', 'good', 'hard'].map(rating => value?.[rating])
  if (used.some(key => !VOCAB_SHORTCUT_KEYS.includes(key)) || new Set(used).size !== used.length) return null
  const wrong = [DEFAULT_VOCAB_SHORTCUTS.wrong, ...VOCAB_SHORTCUT_KEYS].find(key => !used.includes(key))
  return normalizeVocabShortcuts({ easy: used[0], good: used[1], hard: used[2], wrong })
}
