// Pure edits on an authored paper (crates/ielts-domain/src/authored.rs).
// Every function returns a new paper; unchanged parts keep their identity.
// Paths are the dotted ones problems use, e.g. `groups.0.questions.2.prompt`.

export const TASK_TYPES = [
  'single_choice', 'multiple_choice', 'true_false_not_given', 'yes_no_not_given',
  'matching_information', 'matching_headings', 'matching_features', 'matching_sentence_endings',
  'classification', 'sentence_completion', 'summary_completion', 'note_completion',
  'table_completion', 'form_completion', 'flowchart_completion', 'diagram_label_completion',
  'plan_map_label_completion', 'short_answer'
]

const BANK_TYPES = new Set(['matching_information', 'matching_headings', 'matching_features', 'matching_sentence_endings', 'classification'])
// Completion tasks that may offer a word list or lettered choices instead of typed answers.
const OPTIONAL_BANK_TYPES = new Set(['summary_completion', 'flowchart_completion', 'diagram_label_completion', 'plan_map_label_completion'])

export const JUDGE_WORDS = {
  true_false_not_given: ['TRUE', 'FALSE', 'NOT GIVEN'],
  yes_no_not_given: ['YES', 'NO', 'NOT GIVEN']
}

const READING_ONLY = new Set(['true_false_not_given', 'yes_no_not_given', 'matching_headings'])
export const taskTypes = (activity) => activity === 'listening' ? TASK_TYPES.filter((type) => !READING_ONLY.has(type)) : TASK_TYPES

/** 'own' options per question, a shared 'bank', 'judge' words, or typed 'text'. */
export function answerKind(type) {
  if (type === 'single_choice' || type === 'multiple_choice') return 'own'
  if (JUDGE_WORDS[type]) return 'judge'
  return BANK_TYPES.has(type) ? 'bank' : 'text'
}

export const bankAllowed = (type) => BANK_TYPES.has(type) || OPTIONAL_BANK_TYPES.has(type)
export const isCompletion = (type) => answerKind(type) === 'text' && type !== 'short_answer'
// Choice and true/false tasks have no blanks; a heading's blank stands in the passage.
export const takesBlanks = (type) => ['text', 'bank'].includes(answerKind(type)) && type !== 'matching_headings'

const newId = (prefix) => `${prefix}${Math.random().toString(36).slice(2, 10)}`

// ---- Answers that name an option ----

// Like the backend, ignore case and outer spaces: `a` names option A.
const labelKey = (value) => value.trim().toLowerCase()
const optionIndex = (options, value = '') => options.findIndex((option) => labelKey(option.label) === labelKey(value))

/** The labels the answer names, spelled as the options spell them, in option order. */
export function tickedLabels(options, answer) {
  const named = new Set(answer.map(labelKey))
  return options.map((option) => option.label).filter((label) => named.has(labelKey(label)))
}

export const unknownAnswers = (options, answer) => answer.filter((value) => value.trim() && optionIndex(options, value) < 0)

/** The answer after ticking or unticking `label`; unmatched values are dropped. */
export function toggleLabel(options, answer, label, on) {
  const others = tickedLabels(options, answer).filter((value) => value !== label)
  return on ? tickedLabels(options, [...others, label]) : others
}

// ---- Numbering ----

/** Question numbers by id, derived from startNumber, order and points. */
export function numbering(paper) {
  const numbers = new Map()
  let next = paper.startNumber
  for (const group of paper.groups) {
    for (const question of group.questions) {
      const to = next + question.points - 1
      numbers.set(question.id, { from: next, to, label: to > next ? `${next}-${to}` : `${next}` })
      next = to + 1
    }
  }
  return numbers
}

const BLANK = /\[\[([^[\]]+)\]\]/g

/** `[[id]]` -> `[[14]]`, for showing in a text field. */
export function toDisplay(text, numbers) {
  return text.replace(BLANK, (match, id) => numbers.has(id) ? `[[${numbers.get(id).label}]]` : match)
}

export function fromDisplay(text, numbers) {
  const ids = new Map([...numbers].map(([id, number]) => [number.label, id]))
  return text.replace(BLANK, (match, label) => ids.has(label) ? `[[${ids.get(label)}]]` : match)
}

// ---- Generic edits ----

function spliced(list, start, remove, ...items) {
  const copy = [...list]
  copy.splice(start, remove, ...items)
  return copy
}

function updateKeys(node, keys, change) {
  if (!keys.length) return change(node)
  const [key, ...rest] = keys
  const value = updateKeys(node[key], rest, change)
  if (value === node[key]) return node
  const copy = Array.isArray(node) ? [...node] : { ...node }
  copy[key] = value
  return copy
}

export const getAt = (paper, path) => path.split('.').reduce((node, key) => node?.[key], paper)
export const updateAt = (paper, path, change) => updateKeys(paper, path.split('.'), change)
export const setAt = (paper, path, value) => updateAt(paper, path, () => value)

export const insertItem = (paper, path, item, index) =>
  updateAt(paper, path, (list) => spliced(list, index ?? list.length, 0, item))
export const removeItem = (paper, path, index) =>
  updateAt(paper, path, (list) => spliced(list, index, 1))

function moved(list, index, delta) {
  const target = index + delta
  if (target < 0 || target >= list.length) return list
  const copy = [...list]
  copy.splice(target, 0, ...copy.splice(index, 1))
  return copy
}

export const moveItem = (paper, path, index, delta) => updateAt(paper, path, (list) => moved(list, index, delta))

// ---- New things ----

export function newPaper(activity, title) {
  const reading = activity === 'reading'
  return {
    schemaVersion: 1,
    activity,
    title,
    category: reading ? 'P1' : null,
    startNumber: 1,
    passage: reading ? { paragraphs: [newParagraph()] } : null,
    audio: null,
    groups: [],
    images: {}
  }
}

export const newParagraph = () => ({ label: null, text: '', imageId: null })

const ROMAN = ['i', 'ii', 'iii', 'iv', 'v', 'vi', 'vii', 'viii', 'ix', 'x', 'xi', 'xii', 'xiii', 'xiv', 'xv', 'xvi', 'xvii', 'xviii', 'xix', 'xx']
const letter = (index) => String.fromCharCode(65 + index)
const optionLabel = (type, index) => type === 'matching_headings' ? (ROMAN[index] ?? `${index + 1}`) : letter(index)
// The labels of these are printed on the passage or the picture, not list positions.
const PRINTED_LABELS = new Set(['matching_information', 'plan_map_label_completion', 'diagram_label_completion'])
/** The label an option gets at `index` when a group of type `from` becomes, or stays, `type`. */
const labelAt = (from, type, option, index) =>
  PRINTED_LABELS.has(from) && PRINTED_LABELS.has(type) ? option.label : optionLabel(type, index)
const blankOptions = (type, count) => Array.from({ length: count }, (_, index) => ({ label: optionLabel(type, index), text: '' }))

function defaultBank(type, paper) {
  if (type === 'matching_information') {
    const labels = paper.passage?.paragraphs.map((paragraph) => paragraph.label).filter(Boolean) ?? []
    if (labels.length) return labels.map((label) => ({ label, text: '' }))
  }
  return blankOptions(type, type === 'matching_headings' ? 4 : 3)
}

export function newQuestion(type) {
  const multiple = type === 'multiple_choice'
  return {
    id: newId('q'),
    prompt: '',
    options: answerKind(type) === 'own' ? blankOptions(type, multiple ? 5 : 3) : [],
    points: multiple ? 2 : 1,
    answer: []
  }
}

export function newBlock(kind) {
  if (kind === 'list') return { type: 'list', items: [''] }
  if (kind === 'table') return { type: 'table', rows: [['', ''], ['', '']], header: true }
  if (kind === 'flow') return { type: 'flow', steps: ['', ''] }
  return { type: kind, text: '' }
}

export function addGroup(paper, type) {
  return insertItem(paper, 'groups', {
    id: newId('g'),
    section: paper.groups.at(-1)?.section ?? 1,
    taskType: type,
    instructions: '',
    content: [],
    options: BANK_TYPES.has(type) ? defaultBank(type, paper) : [],
    allowReuse: type === 'matching_information' || type === 'classification',
    questions: [newQuestion(type)]
  })
}

export const addQuestion = (paper, g) =>
  insertItem(paper, `groups.${g}.questions`, newQuestion(paper.groups[g].taskType))

// ---- Blanks ----

/** Applies `change` to every text field that can hold a blank. */
function mapTexts(paper, change) {
  const list = (items, map) => {
    const next = items.map(map)
    return next.some((item, index) => item !== items[index]) ? next : items
  }
  const patch = (node, values) => Object.entries(values).some(([key, value]) => value !== node[key]) ? { ...node, ...values } : node
  const block = (item) => {
    if (item.type === 'list') return patch(item, { items: list(item.items, change) })
    if (item.type === 'flow') return patch(item, { steps: list(item.steps, change) })
    if (item.type === 'table') return patch(item, { rows: list(item.rows, (row) => list(row, change)) })
    return item.type === 'image' ? item : patch(item, { text: change(item.text) })
  }
  return patch(paper, {
    passage: paper.passage && patch(paper.passage, {
      paragraphs: list(paper.passage.paragraphs, (paragraph) => patch(paragraph, { text: change(paragraph.text) }))
    }),
    groups: list(paper.groups, (group) => patch(group, {
      instructions: change(group.instructions),
      content: list(group.content, block),
      questions: list(group.questions, (question) => patch(question, { prompt: change(question.prompt) }))
    }))
  })
}

const stripBlanks = (text, ids) => ids.reduce((result, id) => result.split(`[[${id}]]`).join(''), text)

export function placedBlanks(paper) {
  const ids = new Set()
  mapTexts(paper, (text) => {
    for (const match of text.matchAll(BLANK)) ids.add(match[1])
    return text
  })
  return ids
}

export function removeQuestion(paper, g, q) {
  const ids = [paper.groups[g].questions[q].id]
  return mapTexts(removeItem(paper, `groups.${g}.questions`, q), (text) => stripBlanks(text, ids))
}

export function removeGroup(paper, g) {
  const ids = paper.groups[g].questions.map((question) => question.id)
  return mapTexts(removeItem(paper, 'groups', g), (text) => stripBlanks(text, ids))
}

/**
 * Puts a blank between `before` and `after` in the text field at `path` of group `g`.
 * A prompt takes its own question's blank. Content takes the first question that
 * has no blank and no prompt (the page would hide the prompt), or a new one
 * numbered after the blank preceding it.
 */
export function insertBlank(paper, g, path, before, after) {
  const group = paper.groups[g]
  const placed = placedBlanks(paper)
  const own = /\.questions\.(\d+)\.prompt$/.exec(path)
  let question = own ? group.questions[own[1]] : group.questions.find((item) => !placed.has(item.id) && !item.prompt.trim())
  if (own && placed.has(question.id)) return paper

  let next = paper
  if (!question) {
    question = newQuestion(group.taskType)
    const marked = setAt(paper, path, `${before}[[\u0000]]${after}`)
    const order = []
    mapTexts({ ...marked, passage: null, groups: [marked.groups[g]] }, (text) => {
      for (const match of text.matchAll(BLANK)) order.push(match[1])
      return text
    })
    const at = order.indexOf('\u0000')
    const indexOf = (id) => group.questions.findIndex((item) => item.id === id)
    const previous = order.slice(0, at).map(indexOf).filter((index) => index >= 0)
    const following = order.slice(at + 1).map(indexOf).filter((index) => index >= 0)
    const index = previous.length ? previous.at(-1) + 1 : following[0]
    next = insertItem(paper, `groups.${g}.questions`, question, index)
  }
  return setAt(next, path, `${before}[[${question.id}]]${after}`)
}

/** Where the caret goes, in the displayed text, once a blank stands right before `after`. */
export function caretAfterBlank(paper, path, after) {
  const text = getAt(paper, path)
  return toDisplay(text.slice(0, text.length - after.length), numbering(paper)).length
}

/** The paragraph a matching-headings question names: where its blank stands. */
export function headingParagraph(paper, id) {
  return paper.passage?.paragraphs.findIndex((paragraph) => paragraph.text.includes(`[[${id}]]`)) ?? -1
}

/** Moves the question's blank to the start of paragraph `index`; -1 removes it. */
export function setHeadingParagraph(paper, id, index) {
  let cleared = mapTexts(paper, (text) => stripBlanks(text, [id]))
  if (index < 0) return cleared
  // A heading needs a lettered paragraph.
  if (!cleared.passage.paragraphs.some((paragraph) => paragraph.label)) cleared = letterParagraphs(cleared, true)
  return updateAt(cleared, `passage.paragraphs.${index}.text`, (text) => `[[${id}]]${text}`)
}

export function letterParagraphs(paper, on) {
  return updateAt(paper, 'passage.paragraphs', (list) =>
    list.map((paragraph, index) => ({ ...paragraph, label: on ? letter(index) : null })))
}

// ---- Options ----

// Where labels follow positions, answers follow their option when the list changes.
// An answer that names no option, such as one typed before the word list, stays for the learner to clear.
function changeOptions(paper, g, q, change) {
  const group = paper.groups[g]
  const list = q == null ? group.options : group.questions[q].options
  const next = change(list)
  if (next === list) return paper
  const labels = new Map()
  const relabelled = next.map((option, index) => {
    const label = labelAt(group.taskType, group.taskType, option, index)
    labels.set(labelKey(option.label), label)
    return option.label === label ? option : { ...option, label }
  })
  const follow = (value) => optionIndex(list, value) < 0 ? value : labels.get(labelKey(value))
  const answers = (question) => ({ ...question, answer: question.answer.map(follow).filter((value) => value !== undefined) })
  if (q != null) return updateAt(paper, `groups.${g}.questions.${q}`, (question) => answers({ ...question, options: relabelled }))
  return setAt(paper, `groups.${g}`, { ...group, options: relabelled, questions: group.questions.map(answers) })
}

export const addOption = (paper, g, q) => changeOptions(paper, g, q, (list) => {
  const type = paper.groups[g].taskType
  const printed = PRINTED_LABELS.has(type)
  // A gap in printed letters (A, C) is filled first, in letter order.
  let index = printed ? 0 : list.length
  while (optionIndex(list, optionLabel(type, index)) >= 0) index += 1
  const label = optionLabel(type, index)
  const later = printed ? list.findIndex((option) => labelKey(option.label) > labelKey(label)) : -1
  return spliced(list, later < 0 ? list.length : later, 0, { label, text: '' })
})
export const removeOption = (paper, g, q, index) => changeOptions(paper, g, q, (list) => spliced(list, index, 1))
export const moveOption = (paper, g, q, index, delta) => changeOptions(paper, g, q, (list) => moved(list, index, delta))

// ---- Table columns ----

const mapRows = (paper, path, change) => updateAt(paper, `${path}.rows`, (rows) => rows.map(change))
export const addColumn = (paper, path) => mapRows(paper, path, (row) => [...row, ''])
export const removeColumn = (paper, path, index) => mapRows(paper, path, (row) => spliced(row, index, 1))
export const moveColumn = (paper, path, index, delta) => mapRows(paper, path, (row) => moved(row, index, delta))

// ---- Task type ----

const JUDGE_SWAP = { TRUE: 'YES', FALSE: 'NO', YES: 'TRUE', NO: 'FALSE' }

/** Changes the task type and keeps every option and answer that still fits. */
export function changeType(paper, g, type) {
  const group = paper.groups[g]
  if (group.taskType === type) return paper
  const kind = answerKind(type)
  const oldList = (question) => question.options.length ? question.options : group.options
  let options = []
  let questions

  if (kind === 'own') {
    questions = group.questions.map((question) => {
      const fresh = newQuestion(type)
      const list = oldList(question).length ? oldList(question) : fresh.options
      const own = list.map((option, index) => ({ ...option, label: labelAt(group.taskType, type, option, index) }))
      const points = type === 'multiple_choice' ? (question.points > 1 ? question.points : 2) : 1
      const answer = tickedLabels(list, question.answer).map((label) => own[optionIndex(list, label)].label).slice(0, points)
      return { ...question, options: own, points, answer }
    })
  } else if (kind === 'bank') {
    const source = group.options.length ? group.options : group.questions.find((question) => question.options.length)?.options
    options = source
      ? source.map((option, index) => ({ ...option, label: labelAt(group.taskType, type, option, index) }))
      : defaultBank(type, paper)
    questions = group.questions.map((question) => {
      const list = oldList(question)
      const index = optionIndex(list, question.answer[0])
      const fits = index >= 0 && options[index]?.text === list[index].text
      return { ...question, options: [], points: 1, answer: fits ? [options[index].label] : [] }
    })
  } else if (kind === 'judge') {
    const words = JUDGE_WORDS[type]
    questions = group.questions.map((question) => {
      const written = (question.answer[0] ?? '').trim().toUpperCase()
      const word = words.includes(written) ? written : JUDGE_SWAP[written]
      return { ...question, options: [], points: 1, answer: words.includes(word) ? [word] : [] }
    })
  } else {
    const keepBank = bankAllowed(type) && group.options.length > 0
    if (keepBank) options = group.options.map((option, index) => ({ ...option, label: labelAt(group.taskType, type, option, index) }))
    const wasTyped = answerKind(group.taskType) === 'text'
    questions = group.questions.map((question) => {
      const list = oldList(question)
      // An answer typed before the word list names no option; it stays, as in changeOptions.
      const typed = wasTyped ? unknownAnswers(list, question.answer) : []
      const named = tickedLabels(list, question.answer).map((label) => optionIndex(list, label))
      let answer = question.answer
      if (keepBank) answer = [...typed, ...named.slice(0, 1).map((index) => options[index].label)]
      else if (list.length) answer = [...typed, ...named.map((index) => list[index].text).filter(Boolean)]
      return { ...question, options: [], points: 1, answer }
    })
  }

  const next = setAt(paper, `groups.${g}`, { ...group, taskType: type, options, questions })
  if (takesBlanks(type) && group.taskType !== 'matching_headings') return next
  const ids = group.questions.map((question) => question.id)
  return mapTexts(next, (text) => stripBlanks(text, ids))
}

// ---- Images ----

export function addImage(paper, dataUrl) {
  const id = newId('img')
  return { paper: { ...paper, images: { ...paper.images, [id]: dataUrl } }, id }
}

export function pruneImages(paper) {
  const used = new Set([
    ...(paper.passage?.paragraphs ?? []).map((paragraph) => paragraph.imageId),
    ...paper.groups.flatMap((group) => group.content.map((block) => block.imageId))
  ])
  const entries = Object.entries(paper.images)
  const kept = entries.filter(([id]) => used.has(id))
  return kept.length === entries.length ? paper : { ...paper, images: Object.fromEntries(kept) }
}
