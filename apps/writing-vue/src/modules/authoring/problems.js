// Words for where a problem sits. `path` is the backend's, e.g. `groups.0.questions.2.answer`.

const FIELDS = new Set([
  'title', 'category', 'startNumber', 'audio', 'passage', 'instructions', 'content', 'options',
  'prompt', 'answer', 'points', 'section', 'taskType', 'label', 'text'
])

// Codes that mean the same to a learner share one wording.
const SAME = { id_duplicate: 'id_missing', option_label_duplicate: 'option_label_missing' }

export const problemKey = (code) => `authoring.problem-${SAME[code] ?? code}`

/** Parts of a location, as [message key, values] pairs. */
export function locate(path, paper, numbers) {
  const parts = path.split('.')
  const places = []
  const group = parts[0] === 'groups' ? paper.groups[parts[1]] : null
  const question = group && parts[2] === 'questions' ? group.questions[parts[3]] : null
  if (parts[1] === 'paragraphs' && parts[2]) places.push(['authoring.paragraph-n', { n: Number(parts[2]) + 1 }])
  if (question) places.push(['authoring.question-n', { n: numbers.get(question.id)?.label }])
  else if (group) places.push(['authoring.group-n', { n: Number(parts[1]) + 1 }])
  // An option's `label` is not a paragraph letter.
  const field = parts.includes('options') ? 'options' : [...parts].reverse().find((part) => FIELDS.has(part))
  if (field) places.push([`authoring.field-${field}`, {}])
  return places
}
