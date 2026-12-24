import { uiLocale } from '@/i18n/index.js'
import { TOUR_CHAPTERS } from './chapters/index.js'

// Every chapter's steps in one list, each pointing back at its chapter.
export const TOUR_STEPS = Object.freeze(
  TOUR_CHAPTERS.flatMap((chapter) => chapter.steps.map((step) => ({ ...step, chapter })))
)

/** The screen chapters, without the welcome card's own. */
export const CHAPTERS = Object.freeze([...new Set(TOUR_STEPS.map((step) => step.chapter))].slice(1))

/** Pick the [zh, en] variant for the app's current UI locale. */
export function pick(pair) {
  return pair[uiLocale.value === 'en-US' ? 1 : 0]
}

export function firstStepOf(chapter) {
  return TOUR_STEPS.findIndex((step) => step.chapter === chapter)
}
