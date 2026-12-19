import { readPreferenceSnapshot, setPreferenceDurable } from '@/composables/useTauriPreferences.js'

export const VOCAB_NOTES_KEY = 'vocabulary-notes'
let writeTail = Promise.resolve()

export async function readVocabNotes(snapshot) {
  const values = snapshot ?? await readPreferenceSnapshot([VOCAB_NOTES_KEY])
  if (!values.has(VOCAB_NOTES_KEY)) return {}
  const notes = values.get(VOCAB_NOTES_KEY)
  // A stored value we cannot read is a failed read: writing a merged blob back would wipe it.
  if (notes && typeof notes === 'object' && !Array.isArray(notes)) return notes
  throw new Error('Vocabulary notes are unreadable; refusing to overwrite them.')
}

export function vocabNoteFor(notes, listId, itemId) {
  const scope = listId || 'all'
  const group = Object.hasOwn(notes, scope) ? notes[scope] : null
  return group && Object.hasOwn(group, itemId) && typeof group[itemId] === 'string' ? group[itemId] : ''
}

export function saveVocabNote(listId, itemId, value) {
  return updateVocabNotes(listId, { [itemId]: value })
}

export function updateVocabNotes(listId, changes) {
  const scope = listId || 'all'
  const operation = writeTail.then(async () => {
    const notes = await readVocabNotes()
    const stored = Object.hasOwn(notes, scope) ? notes[scope] : {}
    if (!stored || typeof stored !== 'object' || Array.isArray(stored)) {
      throw new Error('Vocabulary notes are unreadable; refusing to overwrite them.')
    }
    const words = { ...stored }
    for (const [itemId, value] of Object.entries(changes)) {
      const note = String(value || '').trim()
      if (note) Object.defineProperty(words, itemId, { value: note, enumerable: true, writable: true, configurable: true })
      else delete words[itemId]
    }
    const next = { ...notes, [scope]: words }
    await setPreferenceDurable(VOCAB_NOTES_KEY, next)
    return next
  })
  writeTail = operation.catch(() => undefined)
  return operation
}
