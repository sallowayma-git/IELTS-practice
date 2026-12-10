// Every mode = how the prompt is presented x how the answer is given.
// meaning: 'setting' follows the showMeaning setting, 'always' ignores it, 'never' hides it
// (choice modes show meanings as options instead). Typed modes always mask the meaning.

export const MODES = Object.freeze({
  dictation: { id: 'dictation', promptKey: 'dictation.prompt-dictation', input: 'type', audioOnLoad: true, meaning: 'setting', showWord: false },
  recall: { id: 'recall', promptKey: 'dictation.prompt-recall', input: 'type', audioOnLoad: false, meaning: 'always', showWord: false },
  listen_choice: { id: 'listen_choice', promptKey: 'dictation.prompt-listen-choice', input: 'choice', audioOnLoad: true, meaning: 'never', showWord: false },
  word_choice: { id: 'word_choice', promptKey: 'dictation.prompt-word-choice', input: 'choice', audioOnLoad: false, meaning: 'never', showWord: true },
  walkman: { id: 'walkman', promptKey: 'dictation.prompt-walkman', input: 'none', audioOnLoad: false, meaning: 'never', showWord: true }
})

export const MODE_LABEL_KEYS = Object.freeze({
  smart: 'dictation.mode-smart',
  dictation: 'dictation.mode-dictation',
  listen_choice: 'dictation.mode-listen-choice',
  word_choice: 'dictation.mode-word-choice',
  recall: 'dictation.mode-recall',
  walkman: 'dictation.mode-walkman'
})

// Smart mode: one lookup per source. Pool kind and list id win over the word's own tags.
const BY_POOL_KIND = { listeningMistakes: 'dictation', dictationMistakes: 'dictation' }
const BY_LIST_ID = {
  'spelling-errors-master': 'dictation',
  'spelling-errors-p1': 'dictation',
  'spelling-errors-p4': 'dictation',
  'reading-highlights': 'word_choice',
  listening: 'listen_choice'
}
const BY_TAG = {
  'listening-spelling': 'dictation',
  'listening-spelling-p1': 'dictation',
  'listening-spelling-p4': 'dictation',
  reading: 'word_choice',
  listening: 'listen_choice'
}

function smartMode(item, pool) {
  const byList = (pool?.listIds || []).length === 1 ? BY_LIST_ID[pool.listIds[0]] : undefined
  const byTag = (item?.tags || []).map(tag => BY_TAG[tag]).find(Boolean)
  return BY_POOL_KIND[pool?.kind] ?? byList ?? byTag ?? 'dictation'
}

/** Concrete mode id for one word. Choice modes need a meaning to ask about. */
export function resolveMode(mode, item, pool) {
  const picked = mode === 'smart' ? smartMode(item, pool) : mode
  const spec = MODES[picked] || MODES.dictation
  const needsMeaning = spec.input === 'choice' || spec.meaning === 'always'
  if (needsMeaning && !String(item?.definition || '').trim()) return 'dictation'
  return spec.id
}

export function modeSpec(modeId) {
  return MODES[modeId] || MODES.dictation
}

export function showsMeaning(spec, settings) {
  if (spec.meaning === 'always') return true
  return spec.meaning === 'setting' && Boolean(settings?.showMeaning)
}
