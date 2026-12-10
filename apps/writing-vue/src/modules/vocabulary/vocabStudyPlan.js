import { DEFAULT_VOCAB_SHORTCUTS, normalizeVocabShortcuts } from './vocabReviewShortcuts.js'

export const DEFAULT_VOCAB_STUDY_PLAN = Object.freeze({
  newLimit: 20, reviewLimit: 100, masteryCount: 4, notify: true, theme: 'auto',
  defaultMode: 'review', shortcuts: DEFAULT_VOCAB_SHORTCUTS
})

export function normalizeVocabStudyPlan(plan, defaults = DEFAULT_VOCAB_STUDY_PLAN) {
  const valid = (value, min, max) => Number.isInteger(value) && value >= min && value <= max
  return {
    newLimit: valid(plan?.newLimit, 0, 200) ? plan.newLimit : defaults.newLimit,
    reviewLimit: valid(plan?.reviewLimit, 1, 300) ? plan.reviewLimit : defaults.reviewLimit,
    masteryCount: valid(plan?.masteryCount, 1, 10) ? plan.masteryCount : defaults.masteryCount,
    theme: ['auto', 'light', 'dark'].includes(plan?.theme) ? plan.theme : defaults.theme,
    notify: typeof plan?.notify === 'boolean' ? plan.notify : defaults.notify,
    defaultMode: ['review', 'dictation'].includes(plan?.defaultMode) ? plan.defaultMode : defaults.defaultMode,
    shortcuts: (plan?.shortcuts && normalizeVocabShortcuts(plan.shortcuts)) || defaults.shortcuts
  }
}

export function vocabStudyPlanForList(plan, listId) {
  const defaults = normalizeVocabStudyPlan(plan)
  const override = plan?.lists && Object.hasOwn(plan.lists, listId) ? plan.lists[listId] : null
  return override ? normalizeVocabStudyPlan(override, defaults) : defaults
}

export function mergeVocabStudyPlanEdits(saved, baseline, draft) {
  const edits = normalizeVocabStudyPlan(draft)
  const latest = normalizeVocabStudyPlan(saved)
  const next = { ...saved, ...latest }
  for (const field of ['newLimit', 'reviewLimit', 'masteryCount', 'notify', 'defaultMode']) {
    if (edits[field] !== baseline[field]) next[field] = edits[field]
  }
  if (Object.keys(edits.shortcuts).some(rating => edits.shortcuts[rating] !== baseline.shortcuts[rating])) {
    next.shortcuts = edits.shortcuts
  }
  return next
}
