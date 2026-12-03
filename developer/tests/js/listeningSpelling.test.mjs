import assert from 'node:assert/strict'
import { test } from 'node:test'
import { accumulatedSpellingCount, listeningSpellingTerms, spellingPayloadFromReceipt } from '../../../apps/writing-vue/src/modules/vocabulary/listeningSpelling.js'

const comparison = (userAnswer, extra = {}) => ({ questionId: 'q1', userAnswer, isCorrect: false, ...extra })

function detect(user, correct, lexicon) {
  return listeningSpellingTerms([comparison(user)], { answerKey: { q1: correct } }, lexicon)[0]
}

test('the official submit receipt supplies missing answers while the practice payload supplies Part', () => {
  const payload = { questionGroups: [{ section: 4, questionIds: ['q1'] }] }
  const receipt = { review: { answerKey: { q1: ['transport', 'transportation'] } } }
  const [entry] = listeningSpellingTerms([comparison('tranpsort')], spellingPayloadFromReceipt(payload, receipt))
  assert.deepEqual([entry.term, entry.section, entry.acceptedAnswers], ['transport', 4, ['transport', 'transportation']])
  assert.equal(spellingPayloadFromReceipt(payload, {}), null)
  assert.equal(accumulatedSpellingCount(1, 6), 7)
})

test('matching uses the first accepted answer and first similar token, including unequal phrase lengths', () => {
  const payload = {
    answerKey: { Q1: ['transport lesson', 'transport class'] },
    questionGroups: [{ section: 4, questionIds: ['Q1'] }]
  }
  const [result] = listeningSpellingTerms([
    comparison('tranpsort completely unrelated extra words', { acceptedAnswers: ['transport course; Transport Course | transport lesson'] })
  ], payload)
  assert.deepEqual(result, {
    term: 'transport', userInput: 'tranpsort', tokenIndex: 0,
    questionId: 'q1', section: 4, source: 'p4',
    acceptedAnswers: ['transport course', 'transport lesson', 'transport class'],
    canonicalAnswer: 'transport course', correctAnswer: 'transport lesson,transport class',
    reasonCode: 'transpose', confidence: 0.889, mode: 'phrase-token',
    tags: ['listening-spelling', 'listening-spelling-p4']
  })
})

test('one-word keys look past an extra token and normalize punctuation before detection', () => {
  const match = detect('answer, “enviroment”', '(environment).')
  assert.equal(match.term, 'environment')
  assert.equal(match.tokenIndex, 1)
  assert.equal(match.userInput, 'enviroment')
  assert.equal(match.reasonCode, 'edit')
  assert.equal(match.confidence, 0.909)
  assert.equal(match.mode, 'single-token')
  assert.equal(detect('environment!!!', 'Environment'), undefined)
})

test('proper nouns, acronyms, inflections and non-words are excluded', () => {
  assert.equal(detect('Oxfrod', 'Oxford'), undefined)
  assert.equal(detect('Seaatle', 'Seattle', ['banana']), undefined)
  assert.equal(detect('bananna', 'Banana', [{ word: 'banana' }]).term, 'Banana')
  assert.equal(detect('Seaatle', 'Seattle').term, 'Seattle')
  assert.equal(detect('IELTS', 'IELST'), undefined)
  assert.equal(detect('parties', 'party'), undefined)
  assert.equal(detect('cleaning', 'clean'), undefined)
  assert.equal(detect('2022-02-02', '2022-01-02'), undefined)
  assert.equal(detect('cat', 'cot'), undefined)
})

test('each question contributes its own observation, even when it is the same word', () => {
  const rows = [
    comparison('enviroment', { questionKind: 'unknown' }),
    comparison('enviroment', { questionId: 'q2', questionKind: 'form_completion' }),
    comparison('enviroment', { questionId: 'q3', isCorrect: true }),
    comparison('enviroment', { questionId: 'q4', isCorrect: null })
  ]
  const results = listeningSpellingTerms(rows, {
    answerKey: { q1: 'environment', q2: 'environment', q3: 'environment', q4: 'environment' },
    questionGroups: [{ section: 1, questionIds: ['q1'] }, { section: 4, questionIds: ['q2'] }]
  })
  assert.deepEqual(results.map(({ questionId, source }) => [questionId, source]), [['q1', 'p1'], ['q2', 'p4']])
})
