import { firstSense } from './choiceOptions.js'
import { spokenTerm } from './spellingMatch.js'

export const HIDDEN_WORD = '——————'
export const HIDDEN_TEXT = '***'

/** Chinese to read aloud: first sense, no POS tags, only CJK / letters / digits. */
export function meaningSpeech(definition) {
  const sense = firstSense(definition)
  return sense.replace(/[^\p{Script=Han}\p{L}\p{N}]+/gu, ' ').replace(/\s+/g, ' ').trim()
}

export function spellableLetters(term) {
  return [...String(term ?? '').toLowerCase()].filter(char => /[a-z]/.test(char)).map(char => char.toUpperCase())
}

/** speakWord and speakMeaning can never both be off. */
export function effectiveWalkman(walkman) {
  const speakWord = walkman.speakWord || !walkman.speakMeaning
  return { ...walkman, speakWord }
}

/** Clips of one repetition, in order. No gaps between them. */
export function repetitionClips(item, walkman) {
  const flags = effectiveWalkman(walkman)
  const clips = []
  if (flags.speakWord) clips.push({ kind: 'word', text: item.term })
  if (flags.speakWord && flags.spellLetters) {
    clips.push(...spellableLetters(spokenTerm(item.term)).map(letter => ({ kind: 'letter', text: letter })))
    clips.push({ kind: 'word', text: item.term })
  }
  const meaning = meaningSpeech(item.definition)
  if (flags.speakMeaning && meaning) clips.push({ kind: 'meaning', text: meaning })
  return clips
}
