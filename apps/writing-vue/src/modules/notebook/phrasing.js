import { t } from '../../i18n/index.js'
/**
 * 札记 phrase bank — how a day's deterministic facts are put into words.
 *
 * Zero model calls. Rules (insight.js, compose.js) decide WHAT a day says; this
 * file decides how it is worded. Every slot has at least six plain variants, so
 * a fortnight of entries does not read like one template.
 *
 *   BANK   fact type -> condition key -> variants ("{name}" = a fact field)
 *   RULES  fact type -> (facts) => condition key, or null to say nothing
 *
 * Picking is seeded and stable. Each fact type + condition key owns a
 * "shuffle bag": calendar days are cut into blocks as long as the variant list,
 * and every block is a seeded permutation of the list. So the same date always
 * yields the same wording on every reload and device, different days differ,
 * and two consecutive days never share a variant. A fact that is missing, or a
 * placeholder that cannot be filled, yields no sentence at all: never a dangling
 * "{x}" or stray punctuation.
 *
 * Wording rules: "这一天" appears only in the opening line of an entry. No "今天"
 * anywhere (entries are often historical). No cheerleading, no exclamation marks,
 * no emoji. Numbers are whole percents, half bands, or "对 11/14" counts, never
 * decimals or "+21%".
 */

/** A gap this long (in calendar days) since the previous practiced day is worth a remark. */
export const LONG_GAP_DAYS = 5

const firstMatch = (table) => (facts) => table.find(([test]) => test(facts))?.[1] ?? null

const NOTE_KEYS = {
  new_candidate: 'new',
  created: 'new',
  reinforced: 'reinforced',
  promoted: 'promoted',
  refined: 'refined',
  improved: 'improved',
  regressed: 'regressed',
  contradicted: 'contradicted',
  superseded: 'superseded'
}

export const BANK = {
  // ---- headings (used when a day has no reading movement to name)
  title: {
    get improved() {
      return [
        t('notebook.progress-on-type'),
        t('notebook.a-solid-attempt-at-type'),
        t('notebook.a-step-forward-on-type'),
        t('notebook.a-strong-result-on-type'),
        t('notebook.more-consistency-on-type'),
        t('notebook.steadier-results-on-type')
      ]
    },
    get recurring() {
      return [
        t('notebook.keep-working-on-type'),
        t('notebook.type-results-are-still-uneven'),
        t('notebook.revisit-type'),
        t('notebook.take-another-look-at-type'),
        t('notebook.more-practice-with-type'),
        t('notebook.focus-on-type-next')
      ]
    },
    get quiet() {
      return [
        t('notebook.a-quiet-day'),
        t('notebook.a-day-without-practice'),
        t('notebook.a-blank-page'),
        t('notebook.no-new-practice-that-day'),
        t('notebook.no-practice-on-this-page'),
        t('notebook.no-practice-recorded')
      ]
    },
    get noted() {
      return [
        t('notebook.a-new-insight'),
        t('notebook.a-new-observation-to-keep'),
        t('notebook.something-new-on-this-page'),
        t('notebook.a-point-worth-noting'),
        t('notebook.one-new-observation'),
        t('notebook.an-observation-added')
      ]
    },
    get first() {
      return [
        t('notebook.your-notebook-begins'),
        t('notebook.the-starting-point'),
        t('notebook.your-first-page'),
        t('notebook.day-one'),
        t('notebook.a-starting-point-for-your-notebook'),
        t('notebook.first-day-of-practice')
      ]
    },
    get gap() {
      return [
        t('notebook.back-after-a-break'),
        t('notebook.picking-up-after-a-gap'),
        t('notebook.practice-resumes'),
        t('notebook.back-to-practice'),
        t('notebook.practice-after-time-away'),
        t('notebook.starting-again-after-a-pause')
      ]
    },
    get several() {
      return [
        t('notebook.a-full-practice-day'),
        t('notebook.practice-sessions-back-to-back'),
        t('notebook.several-sessions-in-one-day'),
        t('notebook.a-record-of-several-sessions'),
        t('notebook.a-busy-practice-day'),
        t('notebook.several-sets-in-one-sitting')
      ]
    },
    get single() {
      return [
        t('notebook.one-practice-session'),
        t('notebook.one-session-completed'),
        t('notebook.one-session-on-its-own'),
        t('notebook.a-short-practice-session'),
        t('notebook.a-single-practice-session'),
        t('notebook.one-practice-set')
      ]
    },
    get writing() {
      return [
        t('notebook.a-day-of-writing'),
        t('notebook.time-spent-writing'),
        t('notebook.writing-practice'),
        t('notebook.the-day-s-writing'),
        t('notebook.writing-for-the-day'),
        t('notebook.a-day-focused-on-writing')
      ]
    },
    // Integration-only fallback: a day with coach feedback but no attempt,
    // writing or skill movement still needs a heading (see RULES.title).
    get coach() {
      return [
        t('notebook.a-day-with-coach-feedback'),
        t('notebook.working-with-coach-explanations'),
        t('notebook.a-closer-look-at-coach-feedback'),
        t('notebook.a-conversation-with-coach'),
        t('notebook.time-spent-reviewing-coach-explanations'),
        t('notebook.a-record-of-coach-feedback')
      ]
    }
  },

  // ---- the daily headline (①): the one sentence a card leads with
  insightTitle: {
    get both() {
      return [
        t('notebook.you-improved-on-up-while-down-still'),
        t('notebook.progress-on-up-with-more-work-to'),
        t('notebook.up-improved-while-down-is-still-uneven'),
        t('notebook.up-moved-forward-but-you-still-lost'),
        t('notebook.up-went-well-focus-on-down-next'),
        t('notebook.up-is-improving-keep-practising-down')
      ]
    },
    get readingUp() {
      return [
        t('notebook.you-improved-on-up'),
        t('notebook.progress-on-up'),
        t('notebook.a-steadier-result-on-up'),
        t('notebook.a-step-forward-on-up'),
        t('notebook.up-went-better-than-before'),
        t('notebook.up-is-becoming-more-consistent')
      ]
    },
    get readingMiss() {
      return [
        t('notebook.you-still-lost-marks-on-down'),
        t('notebook.keep-an-eye-on-down'),
        t('notebook.down-accounted-for-most-of-the-lost'),
        t('notebook.more-practice-with-down-will-help'),
        t('notebook.the-down-result-is-still-uneven'),
        t('notebook.focus-on-down-next')
      ]
    }
  },

  // ---- ③ writing
  writingLine: {
    get average() {
      return [
        t('notebook.you-submitted-count-essays-at-about-band'),
        t('notebook.your-count-essays-scored-about-band-band'),
        t('notebook.you-submitted-count-essays-averaging-band-band'),
        t('notebook.count-essays-were-scored-at-about-band'),
        t('notebook.your-count-writing-submissions-scored-around-band'),
        t('notebook.you-submitted-count-essays-with-an-average')
      ]
    }
  },

  // ---- ⑤ the one thing for tomorrow
  tomorrow: {
    get readingDown() {
      return [
        t('notebook.tomorrow-complete-one-name-set-and-review'),
        t('notebook.tomorrow-complete-one-name-set-and-check'),
        t('notebook.tomorrow-try-a-new-name-set-before'),
        t('notebook.tomorrow-revisit-the-name-questions-you-missed'),
        t('notebook.tomorrow-focus-on-name-and-explain-why'),
        t('notebook.tomorrow-do-one-name-set-and-review')
      ]
    },
    get keep() {
      return [
        t('notebook.tomorrow-finish-one-full-practice-set'),
        t('notebook.tomorrow-keep-your-pace-steady-through-one'),
        t('notebook.tomorrow-follow-your-plan-and-finish-one'),
        t('notebook.tomorrow-set-aside-enough-time-for-one'),
        t('notebook.tomorrow-complete-one-set-before-reviewing-the'),
        t('notebook.tomorrow-keep-your-current-pace-and-finish')
      ]
    }
  },

  planLink: {
    get link() {
      return [
        t('notebook.start-with-label-from-your-plan'),
        t('notebook.label-is-already-on-your-plan-and'),
        t('notebook.your-plan-already-includes-label-start-there'),
        t('notebook.label-matches-your-plan-so-do-it'),
        t('notebook.begin-with-label-from-the-plan'),
        t('notebook.follow-the-plan-and-do-label-first')
      ]
    }
  },

  // ---- opening line of the 观察 paragraph: the only place "这一天" may appear
  opening: {
    get first() {
      return [
        t('notebook.this-is-the-first-entry-in-your'),
        t('notebook.your-notebook-starts-with-this-day-s'),
        t('notebook.the-first-page-records-what-you-did'),
        t('notebook.this-day-is-the-starting-point-for'),
        t('notebook.this-page-begins-with-the-day-s'),
        t('notebook.the-notebook-starts-with-this-practice-record')
      ]
    },
    get gap() {
      return [
        t('notebook.you-resumed-practice-after-gap-days-away'),
        t('notebook.you-got-back-to-practice-after-gap'),
        t('notebook.after-gap-days-away-you-returned-to'),
        t('notebook.your-previous-practice-was-gap-days-earlier'),
        t('notebook.you-recorded-a-practice-session-after-a'),
        t('notebook.you-started-practising-again-after-a-break')
      ]
    },
    get quiet() {
      return [
        t('notebook.there-was-no-practice-that-day'),
        t('notebook.no-new-practice-was-recorded-that-day'),
        t('notebook.there-is-no-practice-record-for-that'),
        t('notebook.there-was-nothing-to-record-on-this'),
        t('notebook.no-questions-or-essays-were-submitted-that'),
        t('notebook.this-day-has-no-practice-entries')
      ]
    },
    get noted() {
      return [
        t('notebook.no-practice-that-day-and-one-new'),
        t('notebook.no-new-practice-one-new-observation-was'),
        t('notebook.this-entry-records-an-observation-from-a'),
        t('notebook.no-practice-was-recorded-a-new-observation'),
        t('notebook.you-answered-no-questions-that-day-the'),
        t('notebook.this-day-has-no-practice-and-one')
      ]
    }
  },

  attempts: {
    get single_timed() {
      return [
        t('notebook.you-completed-attempts-practice-in-about-minutes'),
        t('notebook.practice-sessions-completed-attempts-time-about-minutes'),
        t('notebook.you-spent-about-minutes-minutes-on-attempts'),
        t('notebook.practice-took-about-minutes-minutes-across-attempts'),
        t('notebook.you-recorded-attempts-practice-session-in-about'),
        t('notebook.time-spent-practising-about-minutes-minutes-over')
      ]
    },
    get single() {
      return [
        t('notebook.practice-sessions-attempts'),
        t('notebook.you-completed-attempts-practice-session'),
        t('notebook.practice-completed-attempts-session'),
        t('notebook.you-recorded-attempts-practice-session'),
        t('notebook.you-finished-attempts-practice-session'),
        t('notebook.sessions-completed-that-day-attempts')
      ]
    },
    get several_timed() {
      return [
        t('notebook.you-completed-attempts-practice-sessions-in-about'),
        t('notebook.you-practised-attempts-times-for-about-minutes'),
        t('notebook.the-attempts-practice-sessions-took-about-minutes'),
        t('notebook.you-logged-attempts-completed-sessions-and-about'),
        t('notebook.practice-total-attempts-sessions-in-about-minutes'),
        t('notebook.you-spent-about-minutes-minutes-across-attempts')
      ]
    },
    get several() {
      return [
        t('notebook.you-completed-attempts-practice-sessions-that-day'),
        t('notebook.completed-practice-sessions-attempts'),
        t('notebook.you-practised-attempts-times-that-day'),
        t('notebook.practice-sessions-recorded-attempts'),
        t('notebook.you-finished-attempts-practice-sessions'),
        t('notebook.total-practice-sessions-attempts')
      ]
    }
  },

  // Study-plan lead line above the open items.
  practice: {
    get single() {
      return [
        t('notebook.label-is-left-on-your-plan-start'),
        t('notebook.start-your-next-practice-with-label'),
        t('notebook.label-is-the-only-item-left-for'),
        t('notebook.label-is-still-open-on-your-plan'),
        t('notebook.you-have-label-left-make-it-your'),
        t('notebook.finish-the-last-item-on-your-plan')
      ]
    },
    get several() {
      return [
        t('notebook.you-have-count-items-left-start-with'),
        t('notebook.there-are-count-practice-items-left-do'),
        t('notebook.you-have-count-upcoming-practices-start-with'),
        t('notebook.count-practices-remain-on-your-plan-begin'),
        t('notebook.there-are-count-items-on-your-plan'),
        t('notebook.there-are-count-practices-left-work-through')
      ]
    }
  },

  // ---- weekly headline, only when the digest has no observation to take a title from
  weekTitle: {
    get writing() {
      return [
        t('notebook.this-week-s-writing-is-taking-shape'),
        t('notebook.a-week-focused-on-writing'),
        t('notebook.more-writing-practice-this-week'),
        t('notebook.writing-was-your-main-focus'),
        t('notebook.most-of-your-practice-was-writing'),
        t('notebook.your-writing-routine-is-settling-in')
      ]
    },
    get reading() {
      return [
        t('notebook.a-week-focused-on-reading'),
        t('notebook.a-record-of-your-recent-reading-practice'),
        t('notebook.reading-was-your-main-focus'),
        t('notebook.more-reading-practice-this-week'),
        t('notebook.most-of-your-recent-sets-were-reading'),
        t('notebook.your-reading-routine-is-becoming-more-consistent')
      ]
    },
    get general() {
      return [
        t('notebook.a-review-of-your-recent-work'),
        t('notebook.a-summary-of-this-period'),
        t('notebook.some-observations-from-recent-practice'),
        t('notebook.recent-practice-records'),
        t('notebook.looking-back-at-recent-practice'),
        t('notebook.a-summary-and-observations-from-recent-practice')
      ]
    }
  },

  // ---- memory notes: each (bank, key, day) is one pick
  note: {
    get new() {
      return [
        t('notebook.this-is-a-new-observation'),
        t('notebook.this-pattern-only-just-appeared'),
        t('notebook.this-observation-was-recorded-for-the-first'),
        t('notebook.a-new-observation-was-added'),
        t('notebook.this-pattern-emerged-recently'),
        t('notebook.there-is-now-evidence-to-support-this')
      ]
    },
    get reinforced() {
      return [
        t('notebook.this-observation-was-confirmed-again'),
        t('notebook.the-latest-practice-supported-this-observation-again'),
        t('notebook.the-same-pattern-appeared-again'),
        t('notebook.this-matches-an-earlier-observation'),
        t('notebook.the-latest-result-gives-more-evidence-for'),
        t('notebook.the-same-situation-occurred-again')
      ]
    },
    get promoted() {
      return [
        t('notebook.this-observation-is-now-confirmed-for-future'),
        t('notebook.coach-has-added-this-observation-to-your'),
        t('notebook.repeated-evidence-has-confirmed-this-observation'),
        t('notebook.coach-can-now-use-this-observation-in'),
        t('notebook.repeated-practice-has-confirmed-this-as-an'),
        t('notebook.this-is-now-part-of-what-coach')
      ]
    },
    get refined() {
      return [
        t('notebook.this-observation-is-now-more-precise'),
        t('notebook.the-wording-is-more-accurate-now'),
        t('notebook.this-description-now-better-reflects-your-practice'),
        t('notebook.the-note-was-reworded-for-accuracy'),
        t('notebook.this-observation-has-been-rephrased-to-fit'),
        t('notebook.the-description-is-clearer-than-before')
      ]
    },
    get improved() {
      return [
        t('notebook.this-area-is-improving'),
        t('notebook.there-is-improvement-in-this-area'),
        t('notebook.the-results-are-gradually-improving'),
        t('notebook.this-area-is-getting-stronger'),
        t('notebook.the-result-is-slightly-better-than-before'),
        t('notebook.performance-in-this-area-has-improved')
      ]
    },
    get regressed() {
      return [
        t('notebook.results-have-slipped-in-this-area'),
        t('notebook.the-result-declined-slightly'),
        t('notebook.results-became-uneven-again'),
        t('notebook.this-area-showed-a-decline'),
        t('notebook.performance-was-a-little-weaker-than-before'),
        t('notebook.this-area-became-less-consistent-again')
      ]
    },
    get contradicted() {
      return [
        t('notebook.new-evidence-contradicts-this-observation-it-will'),
        t('notebook.a-new-result-does-not-fit-this'),
        t('notebook.this-observation-has-a-counterexample-and-will'),
        t('notebook.the-day-s-results-don-t-fit'),
        t('notebook.there-is-conflicting-evidence-this-observation-will'),
        t('notebook.the-new-results-differ-from-this-observation')
      ]
    },
    get superseded() {
      return [
        t('notebook.a-newer-observation-has-replaced-this-one'),
        t('notebook.this-observation-has-been-superseded'),
        t('notebook.a-more-recent-finding-replaces-this-note'),
        t('notebook.the-previous-description-has-been-replaced-by'),
        t('notebook.an-updated-observation-has-replaced-the-earlier'),
        t('notebook.the-latest-observation-now-takes-precedence')
      ]
    },
    get other() {
      return [
        t('notebook.this-observation-was-updated'),
        t('notebook.there-is-an-update-on-this-observation'),
        t('notebook.the-record-for-this-observation-changed'),
        t('notebook.this-observation-has-changed'),
        t('notebook.the-record-for-this-observation-is-up'),
        t('notebook.the-wording-of-this-observation-was-adjusted')
      ]
    }
  },

  // A second or later note of the same key on one day: its own verdict, never bare.
  noteAgain: {
    get new() {
      return [
        t('notebook.this-is-another-new-observation'),
        t('notebook.this-pattern-also-only-just-appeared'),
        t('notebook.this-is-another-newly-recorded-observation'),
        t('notebook.this-was-also-noticed-for-the-first'),
        t('notebook.this-pattern-also-emerged-recently'),
        t('notebook.this-adds-another-new-piece-of-evidence')
      ]
    },
    get reinforced() {
      return [
        t('notebook.this-observation-was-also-confirmed'),
        t('notebook.this-also-matches-earlier-observations'),
        t('notebook.this-pattern-also-appeared-again'),
        t('notebook.practice-results-support-this-observation-too'),
        t('notebook.the-latest-result-supports-this-observation-as'),
        t('notebook.this-observation-was-confirmed-again-too')
      ]
    },
    get promoted() {
      return [
        t('notebook.this-observation-is-also-confirmed-for-future'),
        t('notebook.this-was-also-added-to-your-ongoing'),
        t('notebook.repeated-evidence-confirmed-this-observation-as-well'),
        t('notebook.coach-can-also-use-this-observation-in'),
        t('notebook.this-has-also-become-an-ongoing-observation'),
        t('notebook.this-is-also-part-of-what-coach')
      ]
    },
    get refined() {
      return [
        t('notebook.this-observation-is-also-more-precise'),
        t('notebook.this-description-also-better-reflects-your-practice'),
        t('notebook.the-wording-was-also-revised'),
        t('notebook.this-observation-was-also-corrected-for-accuracy'),
        t('notebook.this-observation-was-rephrased-as-well'),
        t('notebook.this-description-is-also-clearer')
      ]
    },
    get improved() {
      return [
        t('notebook.this-area-is-improving-too'),
        t('notebook.results-in-this-area-are-also-getting'),
        t('notebook.this-also-improved-compared-with-earlier-results'),
        t('notebook.this-area-is-also-getting-stronger'),
        t('notebook.this-result-is-slightly-better-as-well'),
        t('notebook.results-in-this-area-have-also-improved')
      ]
    },
    get regressed() {
      return [
        t('notebook.this-area-also-showed-a-decline'),
        t('notebook.results-in-this-area-also-became-uneven'),
        t('notebook.this-result-has-also-slipped'),
        t('notebook.there-was-also-a-drop-in-this'),
        t('notebook.performance-in-this-area-was-also-weaker'),
        t('notebook.this-area-also-became-inconsistent-again')
      ]
    },
    get contradicted() {
      return [
        t('notebook.this-observation-also-has-a-counterexample-and'),
        t('notebook.a-new-result-doesn-t-fit-this'),
        t('notebook.a-counterexample-was-recorded-for-this-observation'),
        t('notebook.this-observation-will-also-be-reviewed'),
        t('notebook.there-is-conflicting-evidence-for-this-observation'),
        t('notebook.the-new-results-differ-from-this-observation-2')
      ]
    },
    get superseded() {
      return [
        t('notebook.a-newer-observation-has-also-replaced-this'),
        t('notebook.this-observation-has-been-superseded-as-well'),
        t('notebook.the-earlier-wording-has-also-been-replaced'),
        t('notebook.a-newer-finding-is-available-for-this'),
        t('notebook.this-previous-wording-has-also-been-replaced'),
        t('notebook.use-the-updated-finding-for-this-observation')
      ]
    },
    get other() {
      return [
        t('notebook.this-observation-changed-as-well'),
        t('notebook.this-one-was-also-updated'),
        t('notebook.the-record-for-this-observation-also-changed'),
        t('notebook.this-one-has-changed-too'),
        t('notebook.this-observation-s-record-was-also-updated'),
        t('notebook.this-wording-was-revised-as-well')
      ]
    }
  },

  changeLead: {
    get both() {
      return [
        t('notebook.improvednames-went-well-results-for-recurringnames-were'),
        t('notebook.you-improved-on-improvednames-keep-an-eye'),
        t('notebook.improvednames-went-smoothly-recurringnames-was-less-consistent'),
        t('notebook.improvednames-is-becoming-more-consistent-revisit-recurringnames'),
        t('notebook.you-made-progress-on-improvednames-keep-practising'),
        t('notebook.improvednames-improved-do-more-practice-on-recurringnames')
      ]
    },
    get improved() {
      return [
        t('notebook.improvednames-went-well'),
        t('notebook.you-improved-on-improvednames'),
        t('notebook.improvednames-went-better-this-time'),
        t('notebook.improvednames-is-becoming-more-consistent'),
        t('notebook.your-results-show-progress-on-improvednames'),
        t('notebook.you-did-well-on-improvednames-this-time')
      ]
    },
    get recurring() {
      return [
        t('notebook.recurringnames-is-still-uneven-and-worth-reviewing'),
        t('notebook.take-another-look-at-recurringnames'),
        t('notebook.keep-an-eye-on-recurringnames'),
        t('notebook.results-for-recurringnames-were-still-uneven-this'),
        t('notebook.recurringnames-still-needs-attention'),
        t('notebook.practise-recurringnames-again')
      ]
    }
  }
}

export const RULES = {
  insightTitle: firstMatch([
    [(f) => f.up && f.down, 'both'],
    [(f) => f.up, 'readingUp'],
    [(f) => f.down, 'readingMiss']
  ]),
  writingLine: (f) => (f.band ? 'average' : null),
  // The tomorrow sentence is picked by the rule that chose its facts (insight.js tomorrowView).
  tomorrow: (f) => f.key || null,
  planLink: (f) => (f.label ? 'link' : null),
  title: firstMatch([
    [(f) => f.quiet, 'quiet'],
    [(f) => f.notesOnly, 'noted'],
    [(f) => f.improved?.length > 0, 'improved'],
    [(f) => f.recurring?.length > 0, 'recurring'],
    [(f) => f.first, 'first'],
    [(f) => f.longGap, 'gap'],
    [(f) => f.attempts > 1, 'several'],
    [(f) => f.attempts === 1, 'single'],
    [(f) => f.written > 0, 'writing'],
    [(f) => f.feedback > 0 || f.reask > 0, 'coach'],
    [() => true, null]
  ]),
  opening: firstMatch([
    [(f) => f.quiet, 'quiet'],
    [(f) => f.notesOnly, 'noted'],
    [(f) => f.first, 'first'],
    [(f) => f.longGap, 'gap'],
    [() => true, null]
  ]),
  attempts: firstMatch([
    [(f) => f.attempts === 1 && f.minutes > 0, 'single_timed'],
    [(f) => f.attempts === 1, 'single'],
    [(f) => f.attempts > 1 && f.minutes > 0, 'several_timed'],
    [(f) => f.attempts > 1, 'several']
  ]),
  changeLead: firstMatch([
    [(f) => f.improved?.length > 0 && f.recurring?.length > 0, 'both'],
    [(f) => f.improved?.length > 0, 'improved'],
    [(f) => f.recurring?.length > 0, 'recurring']
  ]),
  note: (facts) => NOTE_KEYS[facts.kind] || 'other',
  noteAgain: (facts) => NOTE_KEYS[facts.kind] || 'other',
  practice: firstMatch([
    [(f) => f.count === 1, 'single'],
    [(f) => f.count > 1, 'several']
  ]),
  weekTitle: (f) => f.theme || null
}

const MS_PER_DAY = 86_400_000

/** Whole days since 1970-01-01 for "YYYY-MM-DD"; NaN when it is not a date. */
export function dayNumber(day) {
  const match = /^(\d{4})-(\d{2})-(\d{2})$/.exec(String(day || ''))
  if (!match) return Number.NaN
  return Math.floor(Date.UTC(Number(match[1]), Number(match[2]) - 1, Number(match[3])) / MS_PER_DAY)
}

/** Calendar days from `earlier` to `later`; NaN when either is not a date. */
export function daysBetween(earlier, later) {
  return dayNumber(later) - dayNumber(earlier)
}

/** FNV-1a: a stable 32-bit hash of a string (same result on every platform). */
function hash32(text) {
  let hash = 0x811c9dc5
  for (let index = 0; index < text.length; index += 1) {
    hash = Math.imul(hash ^ text.charCodeAt(index), 0x01000193)
  }
  return hash >>> 0
}

/** mulberry32: a small seeded PRNG returning floats in [0, 1). */
function mulberry32(seed) {
  let state = seed >>> 0
  return () => {
    state = (state + 0x6d2b79f5) >>> 0
    let mixed = Math.imul(state ^ (state >>> 15), state | 1)
    mixed ^= mixed + Math.imul(mixed ^ (mixed >>> 7), mixed | 61)
    return ((mixed ^ (mixed >>> 14)) >>> 0) / 4294967296
  }
}

/** The seeded permutation of 0..size-1 owned by one block of days. */
function blockOrder(label, size, block) {
  const random = mulberry32(hash32(`${label}#${block}`))
  const order = Array.from({ length: size }, (_, index) => index)
  for (let index = size - 1; index > 0; index -= 1) {
    const other = Math.floor(random() * (index + 1))
    ;[order[index], order[other]] = [order[other], order[index]]
  }
  return order
}

/**
 * Variant index for a day. One pick per (fact type, key, day): consecutive
 * days' picks are consecutive bag positions, which never repeat (see header).
 */
export function pickIndex(label, size, day) {
  if (size <= 1) return 0
  const raw = dayNumber(day)
  const position = Number.isFinite(raw) ? raw : hash32(String(day))
  // A pair of variants has no room for a shuffle: plain alternation.
  if (size === 2) return (((position + hash32(label)) % 2) + 2) % 2
  const block = Math.floor(position / size)
  const order = blockOrder(label, size, block)
  const previousLast = blockOrder(label, size, block - 1)[size - 1]
  // Only the first two slots can move, so the previous block's last pick is stable.
  if (order[0] === previousLast) [order[0], order[1]] = [order[1], order[0]]
  return order[position - block * size]
}

/** Names of the "{placeholders}" a variant uses, in order. */
export function placeholdersOf(template) {
  return [...String(template).matchAll(/\{(\w+)\}/g)].map((match) => match[1])
}

const present = (value) => value !== undefined && value !== null && value !== '' && !Number.isNaN(value)

/** A sentence ending in "？" or "！" does not also take the template's full stop. */
const tidy = (text) => text.replace(/([。？！?!])。+/g, '$1')

/** Fill a variant from the fact sheet, or '' when any placeholder has no fact. */
export function fill(template, facts) {
  let complete = true
  const text = String(template).replace(/\{(\w+)\}/g, (_, name) => {
    if (!present(facts[name])) complete = false
    return String(facts[name])
  })
  return complete ? tidy(text) : ''
}

/** The condition key RULES chooses for these facts (null: nothing to say). */
export function keyFor(factType, facts) {
  return RULES[factType]?.(facts) ?? null
}

/**
 * One sentence (or heading) for a fact type on a given journal day; '' when
 * the facts do not call for it. Callers wanting one sentence per fact type per
 * day (see compose.js memoryNotes) must not ask twice for the same key.
 */
export function phrase(factType, facts, day) {
  const key = keyFor(factType, facts)
  const variants = key && BANK[factType]?.[key]
  if (!variants) return ''
  const index = pickIndex(`${factType}.${key}`, variants.length, day)
  return fill(variants[index], facts)
}
