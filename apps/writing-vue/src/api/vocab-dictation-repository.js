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
