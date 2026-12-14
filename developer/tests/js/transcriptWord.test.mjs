import assert from 'node:assert/strict'
import { test } from 'node:test'
import { nextTranscriptWord } from '../../../apps/writing-vue/src/modules/practice-listening/transcriptWord.js'

const word = { term: 'harbour' }

test('a valid non-collapsed selection sets the word', () => {
  assert.equal(nextTranscriptWord(null, { type: 'selection', collapsed: false, candidate: word }), word)
})

test('a non-collapsed selection that is not a valid term clears it', () => {
  assert.equal(nextTranscriptWord(word, { type: 'selection', collapsed: false, candidate: null }), null)
})

test('a collapse keeps the word, so the lookup button survives its own press', () => {
  assert.equal(nextTranscriptWord(word, { type: 'selection', collapsed: true }), word)
})

test('a click in the pane clears on a collapsed selection and keeps a live one', () => {
  assert.equal(nextTranscriptWord(word, { type: 'click', collapsed: true }), null)
  assert.equal(nextTranscriptWord(word, { type: 'click', collapsed: false }), word)
})
