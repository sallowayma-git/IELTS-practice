import { invokeData } from '@/api/tauri-bridge.js'

export function recordVocabDictationAnswer(cmd) {
  return invokeData('vocab_record_dictation_answer', { cmd })
}

export async function listVocabDictationMistakes() {
  return await invokeData('vocab_dictation_mistakes') || []
}

export function loadVocabDictationWordAudio(term) {
  return invokeData('vocab_dictation_word_audio', { term })
}

export function setVocabDictationKnown(itemIds, known) {
  return invokeData('vocab_dictation_set_known', { itemIds, known })
}

export async function listVocabDictationKnownIds() {
  return await invokeData('vocab_dictation_known_ids') || []
}

export async function dismissVocabDictationMistakes(itemIds, { alsoRemoveFromReview = false } = {}) {
  return invokeData('vocab_dictation_dismiss_mistakes', { itemIds, alsoRemoveFromReview })
}

// Omit the legacy fixed offset. The desktop uses the calendar zone's rules
// at each answer and due date, including when this caller is a LAN tablet.
export function loadVocabDictationMistakeFacets() {
  return invokeData('vocab_dictation_mistake_facets')
}

export async function loadVocabDictationStats({ days = 7 } = {}) {
  return invokeData('vocab_dictation_stats', { days })
}
