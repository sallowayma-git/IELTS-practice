import { t } from '../../i18n/index.js'
// Chinese labels for known sentence-error kinds. Unknown stored kinds retain
// their original label rather than inventing a classification.

const ERROR_KIND_LABELS = new Map([
  ['article', 'writing.articles'],
  ['subject_verb_agreement', 'writing.subject-verb-agreement'],
  ['tense', 'writing.tense'],
  ['plural', 'writing.singular-and-plural-forms'],
  ['comma_splice', 'writing.comma-splice'],
  ['word_form', 'writing.word-form'],
  ['punctuation', 'writing.punctuation'],
  ['sentence_structure', 'writing.sentence-structure'],
  ['collocation', 'writing.collocation'],
  ['spelling', 'writing.spelling'],
  ['register', 'writing.register'],
  ['word_choice', 'writing.word-choice'],
  ['referencing', 'writing.reference'],
  ['linking', 'writing.cohesion'],
  ['topic_sentence', 'writing.topic-sentence'],
  ['paragraphing', 'writing.paragraphing'],
  ['position_clarity', 'writing.position'],
  ['development', 'writing.developing-an-argument'],
  ['relevance', 'writing.relevance'],
  ['overview', 'writing.overview'],
  ['data_accuracy', 'writing.data-accuracy'],
  ['other', 'writing.other']
])

/**
 * Label for a stored kind. Unknown values (legacy rows written before the
 * taxonomy existed) are returned unchanged so no information is hidden.
 */
export function errorKindLabel(kind) {
  const key = typeof kind === 'string' ? kind.trim() : ''
  const message = ERROR_KIND_LABELS.get(key || 'other')
  return message ? t(message) : key
}

export function isErrorKind(kind) {
  return ERROR_KIND_LABELS.has(kind)
}
