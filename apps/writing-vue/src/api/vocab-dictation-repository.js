import { invokeCommand, unwrapCommandResponse } from '@/api/tauri-bridge.js'

export async function recordVocabDictationAnswer(cmd) {
  const command = 'vocab_record_dictation_answer'
  return unwrapCommandResponse(await invokeCommand(command, { cmd }), command)
}

export async function listVocabDictationMistakes() {
  const command = 'vocab_dictation_mistakes'
  return unwrapCommandResponse(await invokeCommand(command), command) || []
}

export async function loadVocabDictationWordAudio(term) {
  const command = 'vocab_dictation_word_audio'
  return unwrapCommandResponse(await invokeCommand(command, { term }), command)
}

export async function setVocabDictationKnown(itemIds, known) {
  const command = 'vocab_dictation_set_known'
  return unwrapCommandResponse(await invokeCommand(command, { itemIds, known }), command)
}

export async function listVocabDictationKnownIds() {
  const command = 'vocab_dictation_known_ids'
  return unwrapCommandResponse(await invokeCommand(command), command) || []
}

export async function dismissVocabDictationMistakes(itemIds, { alsoRemoveFromReview = false } = {}) {
  const command = 'vocab_dictation_dismiss_mistakes'
  return unwrapCommandResponse(await invokeCommand(command, { itemIds, alsoRemoveFromReview }), command)
}

export async function loadVocabDictationMistakeFacets() {
  const command = 'vocab_dictation_mistake_facets'
  const utcOffsetMinutes = -new Date().getTimezoneOffset()
  return unwrapCommandResponse(await invokeCommand(command, { utcOffsetMinutes }), command)
}

export async function loadVocabDictationStats({ days = 7 } = {}) {
  const command = 'vocab_dictation_stats'
  const utcOffsetMinutes = -new Date().getTimezoneOffset()
  return unwrapCommandResponse(await invokeCommand(command, { days, utcOffsetMinutes }), command)
}
