import assert from 'node:assert/strict'
import { mockWritingReviewFields } from './mock-writing-review.mjs'

const essay = ' \r\n🧭 Universities must equips students.\r\nPractical projects make very big changes. They recieve feedback.  '
const { annotations, lexical } = mockWritingReviewFields(essay)
assert.deepEqual(annotations.filter(item => item.polarity === 'issue').map(item => item.kind), [
  'word_form', 'word_choice', 'spelling'
])
for (const item of annotations) assert.equal(essay.slice(item.start, item.end), item.quote)
const { source, sentence, sentenceStart, start, end } = lexical.upgrades[0]
assert.equal(essay.slice(start, end), source)
assert.equal(sentence.slice(start - sentenceStart, end - sentenceStart), source)
const { start: synonymStart, end: synonymEnd, term } = lexical.synonyms[0]
assert.equal(essay.slice(synonymStart, synonymEnd), term)
const [usedStart, usedEnd] = lexical.topics[0].chunks[0].used
assert.equal(essay.slice(usedStart, usedEnd), 'Practical projects')
assert.deepEqual(mockWritingReviewFields('practicality equips').annotations, [])
