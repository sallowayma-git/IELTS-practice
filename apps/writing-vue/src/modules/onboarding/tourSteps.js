import { uiLocale } from '@/i18n/index.js'
import { TOUR_CHAPTERS } from './chapters/index.js'

// Every chapter's steps in one list; chapters without steps vanish.
export const TOUR_STEPS = Object.freeze(
  TOUR_CHAPTERS.flatMap((chapter) => chapter.steps.map((step) => ({ ...step, chapter: chapter.id })))
)

export const ACTIVE_CHAPTERS = TOUR_CHAPTERS.filter((chapter) => chapter.steps.length > 0)

/** Pick the [zh, en] variant for the app's current UI locale. */
export function pick(pair) {
  return pair[uiLocale.value === 'en-US' ? 1 : 0]
}

export function chapterTitle(id) {
  return pick(TOUR_CHAPTERS.find((chapter) => chapter.id === id).title)
}

export function firstStepOf(chapterId) {
  return Math.max(0, TOUR_STEPS.findIndex((step) => step.chapter === chapterId))
}
