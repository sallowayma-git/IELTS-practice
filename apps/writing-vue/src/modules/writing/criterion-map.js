export const WRITING_ISSUE_CRITERIA = Object.freeze({
  "article": "grammar",
  "subject_verb_agreement": "grammar",
  "tense": "grammar",
  "plural": "grammar",
  "comma_splice": "grammar",
  "word_form": "grammar",
  "punctuation": "grammar",
  "sentence_structure": "grammar",
  "collocation": "lexical",
  "spelling": "lexical",
  "register": "lexical",
  "word_choice": "lexical",
  "referencing": "coherence",
  "linking": "coherence",
  "topic_sentence": "coherence",
  "paragraphing": "coherence",
  "position_clarity": "task",
  "development": "task",
  "relevance": "task",
  "overview": "task",
  "data_accuracy": "task",
  "other": null
})

export function criterionForWritingIssue(kind) {
  return Object.hasOwn(WRITING_ISSUE_CRITERIA, kind) ? WRITING_ISSUE_CRITERIA[kind] : null
}
