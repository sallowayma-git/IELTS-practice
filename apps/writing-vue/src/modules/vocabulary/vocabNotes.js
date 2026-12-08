import { listSettings, upsertSetting } from '@/api/settings-repository.js'

const KEY = 'vocabulary-notes'
let writeTail = Promise.resolve()

export async function readVocabNotes() {
  const { items } = await listSettings('frontend-preferences')
  const entry = items.find(item => item.key === KEY)
  if (!entry) return {}
  // A stored value we cannot read is a failed read: writing a merged blob back would wipe it.
  if (entry.value && typeof entry.value === 'object' && !Array.isArray(entry.value)) return entry.value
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
    const words = { ...(Object.hasOwn(notes, scope) ? notes[scope] : {}) }
    for (const [itemId, value] of Object.entries(changes)) {
      const note = String(value || '').trim()
      if (note) Object.defineProperty(words, itemId, { value: note, enumerable: true, writable: true, configurable: true })
      else delete words[itemId]
    }
    const next = { ...notes, [scope]: words }
    await upsertSetting('frontend-preferences', KEY, next)
    return next
  })
  writeTail = operation.catch(() => undefined)
  return operation
}
