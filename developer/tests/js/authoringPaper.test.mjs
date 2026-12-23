import assert from 'node:assert/strict'
import { test } from 'node:test'

const load = (path) => import(new URL(`../../../apps/writing-vue/src/${path}`, import.meta.url))
const paper = await load('modules/authoring/paper.js')
const { locate, problemKey } = await load('modules/authoring/problems.js')
const { authoringMessages } = await load('i18n/messages/authoring.js')

const reading = (...types) => types.reduce((current, type) => paper.addGroup(current, type), paper.newPaper('reading', 'T'))
const ids = (current, g) => current.groups[g].questions.map((question) => question.id)

test('numbers follow the start number, group order and points', () => {
  let current = reading('multiple_choice', 'short_answer')
  current = paper.setAt(current, 'startNumber', 14)
  const numbers = paper.numbering(current)
  assert.equal(numbers.get(ids(current, 0)[0]).label, '14-15')
  assert.equal(numbers.get(ids(current, 1)[0]).label, '16')
  const moved = paper.moveItem(current, 'groups', 1, -1)
  assert.equal(paper.numbering(moved).get(ids(moved, 0)[0]).label, '14')
})

test('blanks are shown by number and stored by id', () => {
  const current = reading('note_completion')
  const [id] = ids(current, 0)
  const numbers = paper.numbering(current)
  assert.equal(paper.toDisplay(`a [[${id}]] b [[x]]`, numbers), 'a [[1]] b [[x]]')
  assert.equal(paper.fromDisplay('a [[1]] b [[x]]', numbers), `a [[${id}]] b [[x]]`)
})

test('an inserted blank uses a free question, then adds one where it reads', () => {
  let current = paper.insertItem(reading('note_completion'), 'groups.0.content', paper.newBlock('text'))
  const path = 'groups.0.content.0.text'
  current = paper.insertBlank(current, 0, path, 'end ', '')
  const [first] = ids(current, 0)
  assert.equal(current.groups[0].content[0].text, `end [[${first}]]`)
  current = paper.insertBlank(current, 0, path, '', ` end [[${first}]]`)
  const [added, kept] = ids(current, 0)
  assert.equal(kept, first)
  assert.equal(current.groups[0].content[0].text, `[[${added}]] end [[${first}]]`)
  current = paper.removeQuestion(current, 0, 0)
  assert.equal(current.groups[0].content[0].text, ` end [[${first}]]`)
})

test('an inserted blank never takes a question that has a prompt', () => {
  let current = paper.insertItem(reading('note_completion'), 'groups.0.content', paper.newBlock('text'))
  current = paper.setAt(current, 'groups.0.questions.0.prompt', 'Where was it?')
  const [prompted] = ids(current, 0)
  current = paper.insertBlank(current, 0, 'groups.0.content.0.text', 'in ', '')
  const [kept, added] = ids(current, 0)
  assert.equal(kept, prompted)
  assert.equal(current.groups[0].questions[0].prompt, 'Where was it?')
  assert.equal(current.groups[0].content[0].text, `in [[${added}]]`)
})

test('answers name options whatever their case', () => {
  const options = ['A', 'B', 'C', 'D'].map((label) => ({ label, text: '' }))
  assert.deepEqual(paper.tickedLabels(options, ['c', ' a ']), ['A', 'C'])
  assert.deepEqual(paper.tickedLabels(options, ['a', 'Z']), ['A'])
  assert.deepEqual(paper.unknownAnswers(options, ['a', 'Z', '']), ['Z'])
  assert.deepEqual(paper.toggleLabel(options, ['c', 'Z'], 'B', true), ['B', 'C'])
  assert.deepEqual(paper.toggleLabel(options, ['a', 'c', 'Z'], 'A', false), ['C'])
})

test('a lower-case answer survives option and type changes', () => {
  let current = reading('single_choice')
  current = paper.setAt(current, 'groups.0.questions.0.options.1.text', 'right')
  current = paper.setAt(current, 'groups.0.questions.0.answer', ['b'])
  const moved = paper.moveOption(current, 0, 0, 1, -1)
  assert.deepEqual(moved.groups[0].questions[0].answer, ['A'])
  assert.deepEqual(paper.changeType(current, 0, 'multiple_choice').groups[0].questions[0].answer, ['B'])
  assert.deepEqual(paper.changeType(current, 0, 'matching_features').groups[0].questions[0].answer, ['B'])
  assert.deepEqual(paper.changeType(current, 0, 'short_answer').groups[0].questions[0].answer, ['right'])
  const bank = paper.setAt(paper.changeType(current, 0, 'matching_features'), 'groups.0.questions.0.answer', ['b'])
  assert.deepEqual(paper.changeType(bank, 0, 'summary_completion').groups[0].questions[0].answer, ['B'])
  const judged = paper.setAt(paper.changeType(current, 0, 'true_false_not_given'), 'groups.0.questions.0.answer', ['false'])
  assert.deepEqual(paper.changeType(judged, 0, 'yes_no_not_given').groups[0].questions[0].answer, ['NO'])
})

test('a heading question marks the start of one lettered paragraph', () => {
  let current = reading('matching_headings')
  current = paper.insertItem(current, 'passage.paragraphs', { label: null, text: 'second', imageId: null })
  const [id] = ids(current, 0)
  current = paper.setHeadingParagraph(current, id, 1)
  assert.equal(current.passage.paragraphs[1].text, `[[${id}]]second`)
  assert.equal(current.passage.paragraphs[1].label, 'B')
  current = paper.setHeadingParagraph(current, id, 0)
  assert.equal(current.passage.paragraphs[1].text, 'second')
  assert.equal(paper.headingParagraph(current, id), 0)
  assert.equal(paper.headingParagraph(paper.changeType(current, 0, 'short_answer'), id), -1)
})

test('answers follow their option when options move or go', () => {
  let current = reading('single_choice')
  current = paper.setAt(current, 'groups.0.questions.0.answer', ['B'])
  current = paper.setAt(current, 'groups.0.questions.0.options.1.text', 'right')
  current = paper.moveOption(current, 0, 0, 1, -1)
  assert.deepEqual(current.groups[0].questions[0].answer, ['A'])
  assert.equal(current.groups[0].questions[0].options[0].text, 'right')
  current = paper.removeOption(current, 0, 0, 0)
  assert.deepEqual(current.groups[0].questions[0].answer, [])
  assert.deepEqual(current.groups[0].questions[0].options.map((option) => option.label), ['A', 'B'])
})

test('changing the task type keeps what fits', () => {
  let current = reading('single_choice')
  current = paper.setAt(current, 'groups.0.questions.0.options.0.text', 'alpha')
  current = paper.setAt(current, 'groups.0.questions.0.answer', ['A'])
  const bank = paper.changeType(current, 0, 'matching_features')
  assert.equal(bank.groups[0].options[0].text, 'alpha')
  assert.deepEqual(bank.groups[0].questions[0], { ...current.groups[0].questions[0], options: [], answer: ['A'] })
  const typed = paper.changeType(bank, 0, 'sentence_completion')
  assert.deepEqual(typed.groups[0].questions[0].answer, ['alpha'])
  const judged = paper.setAt(paper.changeType(typed, 0, 'true_false_not_given'), 'groups.0.questions.0.answer', ['FALSE'])
  assert.deepEqual(paper.changeType(judged, 0, 'yes_no_not_given').groups[0].questions[0].answer, ['NO'])
})

test('printed letters stay with their paragraph when the list changes', () => {
  let current = reading('matching_information')
  while (current.groups[0].options.length < 3) current = paper.addOption(current, 0)
  current = paper.setAt(current, 'groups.0.questions.0.answer', ['C'])
  const labels = (value) => value.groups[0].options.map((option) => option.label)
  const removed = paper.removeOption(current, 0, null, 1)
  assert.ok(labels(removed).includes('C') && !labels(removed).includes('B'))
  assert.deepEqual(removed.groups[0].questions[0].answer, ['C'])
  assert.deepEqual(labels(paper.addOption(removed, 0)), ['A', 'B', 'C'])
  assert.deepEqual(labels(paper.addOption(current, 0)), ['A', 'B', 'C', 'D'])
})

test('typed answers stay, as unknown ones, when a word list appears', () => {
  let current = paper.setAt(reading('summary_completion'), 'groups.0.questions.0.answer', ['silk', 'raw silk'])
  const before = current.groups[0].questions
  current = paper.addOption(current, 0)
  assert.deepEqual(current.groups[0].questions, before)
  current = paper.moveOption(paper.addOption(current, 0), 0, null, 0, 1)
  const { options, questions } = current.groups[0]
  assert.deepEqual(paper.unknownAnswers(options, questions[0].answer), ['silk', 'raw silk'])
  assert.deepEqual(paper.tickedLabels(options, questions[0].answer), [])
  const emptied = paper.removeOption(paper.removeOption(current, 0, null, 0), 0, null, 0)
  assert.deepEqual(emptied.groups[0].questions, before)
})

test('a new printed letter ignores the case of the ones in use', () => {
  let current = reading()
  for (const label of ['b', 'c']) current = paper.insertItem(current, 'passage.paragraphs', { label, text: label, imageId: null })
  current = paper.addGroup(paper.setAt(current, 'passage.paragraphs.0.label', 'a'), 'matching_information')
  current = paper.setAt(current, 'groups.0.questions.0.answer', ['b'])
  current = paper.addOption(paper.addOption(current, 0), 0)
  assert.deepEqual(current.groups[0].options.map((option) => option.label), ['a', 'b', 'c', 'D', 'E'])
  assert.deepEqual(current.groups[0].questions[0].answer, ['b'])
})

test('typed answers under a word list survive a change of completion type', () => {
  const answers = (value, type) => paper.changeType(value, 0, type).groups[0].questions[0].answer
  const current = paper.setAt(reading('summary_completion'), 'groups.0.questions.0.answer', ['silk', 'raw silk'])
  const listed = paper.setAt(paper.addOption(current, 0), 'groups.0.options.0.text', 'cotton')
  for (const type of ['note_completion', 'flowchart_completion']) assert.deepEqual(answers(listed, type), ['silk', 'raw silk'])
  const named = paper.setAt(listed, 'groups.0.questions.0.answer', ['a'])
  assert.deepEqual(answers(named, 'flowchart_completion'), ['A'])
  assert.deepEqual(answers(named, 'note_completion'), ['cotton'])
  // An unknown option letter does not turn into an accepted typed answer.
  const choice = paper.setAt(reading('single_choice'), 'groups.0.questions.0.answer', ['Z'])
  assert.deepEqual(answers(choice, 'short_answer'), [])
})

test('changing to a choice task letters the options from A and maps the answers', () => {
  const labels = (value) => value.groups[0].questions[0].options.map((option) => option.label)
  let map = reading('matching_information')
  while (map.groups[0].options.length < 4) map = paper.addOption(map, 0)
  map = paper.setAt(paper.removeOption(map, 0, null, 1), 'groups.0.questions.0.answer', ['d'])
  const single = paper.changeType(map, 0, 'single_choice')
  assert.deepEqual(labels(single), ['A', 'B', 'C'])
  assert.deepEqual(single.groups[0].questions[0].answer, ['C'])
  const headings = paper.setAt(reading('matching_headings'), 'groups.0.questions.0.answer', ['iii'])
  const multiple = paper.changeType(headings, 0, 'multiple_choice')
  assert.deepEqual(labels(multiple), ['A', 'B', 'C', 'D'])
  assert.deepEqual(multiple.groups[0].questions[0].answer, ['C'])
})

test('the caret lands after the new blank, even when earlier ones are renumbered', () => {
  const path = 'groups.0.content.0.text'
  let current = paper.insertItem(reading('note_completion'), 'groups.0.content', paper.newBlock('text'))
  current = paper.setAt(current, 'startNumber', 9)
  current = paper.insertBlank(current, 0, path, 'one ', ' end')
  assert.equal(paper.caretAfterBlank(current, path, ' end'), 'one [[9]]'.length)
  // The second question's blank stands first, so the new one goes between and moves it to 11.
  current = paper.addQuestion(current, 0)
  const [first, second] = ids(current, 0)
  const before = `[[${second}]] [[${first}]] `
  current = paper.insertBlank(paper.setAt(current, path, `${before} end`), 0, path, before, ' end')
  assert.equal(paper.toDisplay(current.groups[0].content[0].text, paper.numbering(current)), '[[11]] [[9]] [[10]] end')
  assert.equal(paper.caretAfterBlank(current, path, ' end'), '[[11]] [[9]] [[10]]'.length)
})

test('only tasks that can publish a blank take one', () => {
  const without = paper.TASK_TYPES.filter((type) => !paper.takesBlanks(type))
  assert.deepEqual(without, ['single_choice', 'multiple_choice', 'true_false_not_given', 'yes_no_not_given', 'matching_headings'])
})

test('unused pictures are dropped and listening hides reading-only types', () => {
  const added = paper.addImage(reading(), 'data:image/png;base64,AA==')
  assert.deepEqual(paper.pruneImages(added.paper).images, {})
  const used = paper.setAt(added.paper, 'passage.paragraphs.0.imageId', added.id)
  assert.equal(paper.pruneImages(used), used)
  assert.ok(!paper.taskTypes('listening').includes('matching_headings'))
})

test('every task type and problem code has words', () => {
  for (const type of paper.TASK_TYPES) assert.ok(authoringMessages[`authoring.type-${type}`], type)
  const codes = ['schema_version_unsupported', 'title_missing', 'category_invalid', 'start_number_invalid', 'passage_missing',
    'audio_missing', 'audio_invalid', 'groups_missing', 'questions_missing', 'section_invalid', 'id_missing', 'id_duplicate',
    'task_type_unsupported', 'points_invalid', 'prompt_missing', 'blank_missing', 'blank_unknown', 'blank_duplicate',
    'paragraph_label_missing', 'options_missing', 'option_label_missing', 'option_label_duplicate', 'option_label_ambiguous', 'answer_missing',
    'answer_unknown_option', 'answer_count', 'answer_reused', 'image_missing', 'image_invalid', 'prompt_hidden']
  for (const code of codes) assert.ok(authoringMessages[problemKey(code)], code)
  assert.notEqual(problemKey('option_label_ambiguous'), problemKey('option_label_duplicate'))
  const current = reading('short_answer')
  assert.deepEqual(locate('groups.0.questions.0.answer', current, paper.numbering(current)).map(([key]) => key),
    ['authoring.question-n', 'authoring.field-answer'])
  assert.deepEqual(locate('groups.0.content', current, paper.numbering(current)).map(([key]) => key),
    ['authoring.group-n', 'authoring.field-content'])
})
