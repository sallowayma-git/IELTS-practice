import { t } from '../../i18n/index.js'
/**
 * 札记 (Notebook) composition — journal facts and memories in plain prose.
 *
 * The notebook shows what the system concluded, never how: no counts of jobs
 * or candidates, no ids, no confidence numbers, no coach bookkeeping. Every
 * export returns display data; the view only lays it out.
 *
 * Daily entries are rule-generated (insight.js compares the day with the
 * student's own baseline) and worded by the seeded phrase bank in phrasing.js.
 * No model is involved.
 */
import { dailyReviewOf, dailyTitle } from './daily.js'
import { formatJournalDate, formatMemoryStatement, formatSkillKey } from '../agent-console/format.js'
import { LONG_GAP_DAYS, daysBetween, dayNumber, keyFor, phrase } from './phrasing.js'
import {
  changeRows,
  changedNames,
  headlineFacts,
  moodSignals,
  readingRows,
  shortSkill,
  tomorrowView,
  writingView
} from './insight.js'

const DAY_KEY = /^daily_journal:local:(\d{4}-\d{2}-\d{2})$/
const weekdays = () => [t('notebook.sun'), t('notebook.mon'), t('notebook.tue'), t('notebook.wed'), t('notebook.thu'), t('notebook.fri'), t('notebook.sat')]

const PROBE_PHRASES = {
  get novel_item() { return t('notebook.new-questions') },
  get same_item_retention() { return t('notebook.revisit-the-same-questions') },
  get contrastive_pair() { return t('notebook.comparison-practice') },
  get coach_micro_drill() { return t('notebook.coach-practice') },
  get writing_rewrite() { return t('notebook.rewrite-exercise') }
}

function pick(record, camel, snake) {
  if (!record || typeof record !== 'object') return undefined
  return record[camel] ?? record[snake]
}

function asNumber(value) {
  const number = Number(value)
  return Number.isFinite(number) ? number : 0
}

/**
 * Days whose journal the host has already finished. Reading such a day is a
 * pure read; reading any other day would make the host build a journal, so
 * the notebook never probes dates on its own.
 */
export function journalDaysFromJobs(jobs, limit = 14) {
  const days = new Set()
  for (const job of Array.isArray(jobs) ? jobs : []) {
    if (job?.status !== 'completed') continue
    const match = DAY_KEY.exec(String(pick(job, 'dedupeKey', 'dedupe_key') || ''))
    if (match) days.add(match[1])
  }
  return [...days].sort().reverse().slice(0, limit)
}

/** The host's job list is its most recent jobs only (see `background_job_status`). */
const JOB_WINDOW = 50
export const ENTRY_LIMIT = 14
/** Finished days read to find each entry's previous practiced day (one read each). */
export const JOURNAL_WINDOW = 30

/**
 * The finished days to read, newest first, and whether the job list may have
 * hidden older ones (`cutOff`).
 */
export function journalWindow(jobs) {
  return {
    days: journalDaysFromJobs(jobs, JOURNAL_WINDOW),
    cutOff: (Array.isArray(jobs) ? jobs.length : 0) >= JOB_WINDOW
  }
}

/** A day counts as practiced when it has any practice fact (memory events alone do not; see factSheet). */
export function isPracticed(journal) {
  const facts = journal?.facts && typeof journal.facts === 'object' ? journal.facts : null
  const review = dailyReviewOf(facts)
  return review ? review.findings.length > 0 : Boolean(facts && factSheet(facts, '').practiced)
}

/** Match the entry date and its four preceding calendar days. */
export function inNotebookMoodWindow(sampleDay, entryDay) {
  const gap = daysBetween(sampleDay, entryDay)
  return gap >= 0 && gap < 5
}

export function notebookMoodSample(journal) {
  if (!isPracticed(journal)) return null
  const facts = journal.facts
  const rows = changeRows(facts)
  const hasComparison = rows.some(({ trend }) => ['up', 'down', 'flat'].includes(trend))
  return hasComparison ? moodSignals(rows) : null
}

export function recentNotebookMood(entryDay, samples, streak = 0) {
  let total = 0
  let count = 0
  for (const [day, { up, down }] of samples) {
    if (!inNotebookMoodWindow(day, entryDay)) continue
    total += up - down
    count++
  }
  const average = count ? total / count : 0
  return { up: Math.max(average, 0), down: Math.max(-average, 0), streak }
}

/**
 * The newest practiced day before `days[index]`, read from `practiced` (a Map of
 * day -> boolean, or undefined when that journal could not be read).
 * `null` = no earlier practice exists (first page); `undefined` = unknown,
 * because a day in between could not be read or older days may be hidden.
 */
export function previousPracticedDay(days, index, practiced, cutOff = false) {
  for (const older of days.slice(index + 1)) {
    const flag = practiced.get(older)
    if (flag === undefined) return undefined
    if (flag) return older
  }
  const windowFull = days.length >= JOURNAL_WINDOW
  return cutOff || windowFull ? undefined : null
}

/** "星期五" for a "YYYY-MM-DD" day; '' when it is not a date. */
export function weekdayName(day) {
  const number = dayNumber(day)
  if (!Number.isFinite(number)) return ''
  return t('notebook.message', { p0: (weekdays()[new Date(number * 86_400_000).getUTCDay()]) })
}

/**
 * Consecutive practiced days ending at `days[index]` (itself included). A day
 * that is unknown or unpracticed, or a calendar gap, ends the run.
 */
export function streakLength(days, index, practiced) {
  let length = 0
  for (let at = index; at < days.length && practiced.get(days[at]) === true; at += 1) {
    if (at > index && daysBetween(days[at], days[at - 1]) !== 1) break
    length += 1
  }
  return length
}

export function formatEntryDate(day) {
  const weekday = weekdayName(day)
  if (!/^\d{4}-\d{2}-\d{2}$/.test(String(day || ''))) return formatJournalDate(day)
  return `${formatJournalDate(day)} · ${weekday}`
}

export function readMemory(row) {
  const id = String(row?.id || '')
  if (!id) return null
  return {
    id,
    version: asNumber(row.version) || 1,
    status: String(row.status || 'active').toLowerCase(),
    statement: formatMemoryStatement({ value: row, key: row.canonicalKey }, (entry, field, fallback) => entry.value?.[field] ?? fallback),
    evidenceIds: Array.isArray(row.evidenceObservationIds) ? row.evidenceObservationIds : []
  }
}

/** Active memories as plain sentences, newest first. */
export function rememberedSentences(catalog) {
  const rows = Array.isArray(catalog?.entries) ? catalog.entries : []
  return rows
    .map((row) => ({ memory: readMemory(row), seen: String(row?.lastSeen || row?.firstSeen || '') }))
    .filter(({ memory }) => memory && memory.status === 'active' && memory.statement)
    .sort((left, right) => right.seen.localeCompare(left.seen))
    .map(({ memory }) => memory)
}

/**
 * Every note carries its own verdict. The first note with a phrase key uses the
 * `note` bank; a later note with that key uses `noteAgain`, so the two never
 * collide on the same day and each (bank, key, day) is one bag pick.
 */
function memoryNotes(facts, memoriesById, day) {
  const events = pick(facts, 'memoryEvents', 'memory_events')
  const seen = new Set()
  const keysSeen = new Set()
  const notes = []
  for (const event of Array.isArray(events) ? events : []) {
    const memory = memoriesById.get(String(pick(event, 'memoryId', 'memory_id') || ''))
    if (!memory || seen.has(memory.id)) continue
    seen.add(memory.id)
    const kind = String(pick(event, 'changeKind', 'change_kind') || '')
    const evidenceIds = pick(event, 'evidenceObservationIds', 'evidence_observation_ids')
    const bank = keysSeen.has(keyFor('note', { kind })) ? 'noteAgain' : 'note'
    keysSeen.add(keyFor('note', { kind }))
    notes.push({
      id: memory.id,
      phrase: phrase(bank, { kind }, day),
      statement: memory.statement.replace(/[。．.!！?？\s]+$/u, ''),
      evidenceIds: Array.isArray(evidenceIds) && evidenceIds.length ? evidenceIds : memory.evidenceIds
    })
  }
  return notes
}

/** A name that is plain ASCII ("Task 2") is set off so it does not fuse with the Chinese around it. */
function typeLabel(label) {
  return label && /^[\x20-\x7e]+$/.test(label) ? `「${label}」` : label
}

/**
 * Skill names for the lead, at most three. An all-ASCII list is set off once (「Task 2、Task 1」);
 * a mixed list sets off each ASCII name so it does not fuse with the Chinese around it.
 */
function formatNames(labels) {
  const items = labels.slice(0, 3)
  if (items.length && items.every((label) => /^[\x20-\x7e]+$/.test(label))) return `「${items.join('、')}」`
  return items.map(typeLabel).join('、')
}

/**
 * The flat fact sheet phrasing.js reads. `context.previousDay` is the finished
 * day before this one: a date, `null` (there is none: first page) or
 * `undefined` (not known). The host owns every number (writingEvalSummary,
 * skillDeltas, ...).
 */
export function factSheet(facts, day, context = {}) {
  const rows = changeRows(facts)
  const attempts = asNumber(pick(facts, 'attemptsCount', 'attempts_count'))
  const written = asNumber(pick(facts, 'writingEvalSummary', 'writing_eval_summary')?.completed)
  const feedback = asNumber(pick(facts, 'coachFeedbackCount', 'coach_feedback_count'))
  const reask = asNumber(pick(facts, 'coachReaskCount', 'coach_reask_count'))
  const gap = context.previousDay ? daysBetween(context.previousDay, day) : Number.NaN
  const events = pick(facts, 'memoryEvents', 'memory_events')
  const eventCount = Array.isArray(events) ? events.length : 0
  const improved = rows.filter((row) => row.trend === 'up').map((row) => row.zh)
  const recurring = rows.filter((row) => row.trend === 'down').map((row) => row.zh)
  const practiced = Boolean(attempts || written || feedback || reask || improved.length || recurring.length)
  return {
    day,
    attempts,
    minutes: Math.round(asNumber(pick(facts, 'timeSpentMs', 'time_spent_ms')) / 60000),
    written,
    feedback,
    reask,
    improved,
    recurring,
    improvedNames: formatNames(improved),
    recurringNames: formatNames(recurring),
    type: typeLabel(improved[0] ?? recurring[0]),
    practiced,
    events: eventCount,
    quiet: !practiced && eventCount === 0,
    notesOnly: !practiced && eventCount > 0,
    first: context.previousDay === null,
    gap: gap > 0 ? gap : undefined,
    longGap: gap >= LONG_GAP_DAYS
  }
}

/** The day's writing line; no line when there is no band to state. */
function writingSection(writing, day) {
  if (!writing) return null
  return { lines: [phrase('writingLine', { count: writing.count, band: writing.band ?? '' }, day)].filter(Boolean) }
}

/**
 * The one-sentence headline, or '' when the day has no reading movement to
 * name. Skill deltas carry no baseline, so a "steady" claim is never invented.
 */
function headlineFor(rows, day) {
  return phrase('insightTitle', headlineFacts(rows), day)
}

/**
 * One dated notebook entry from a persisted daily journal. `context` says where
 * the day sits among the finished days: `previousDay` (see previousPracticedDay),
 * `streak` (see streakLength), `plan` (open study-plan items, see nextPractice).
 */
export function buildNotebookEntry(journal, memoriesById = new Map(), context = {}) {
  const facts = journal?.facts && typeof journal.facts === 'object' ? journal.facts : null
  if (!facts) return null
  const day = String(journal.journalDate || journal.journal_date || pick(facts, 'journalDate', 'journal_date') || '')
  const dailyReview = dailyReviewOf(facts)
  if (dailyReview) {
    return {
      day, dateLabel: formatEntryDate(day), weekday: weekdayName(day),
      title: dailyTitle(dailyReview.findings[0]), dailyReview,
      reflection: String(journal.renderedMarkdown ?? '').trim(),
      observations: [], notes: [], summaryLines: [], changes: { improved: [], recurring: [] },
      changeLead: '', mood: context.mood ?? {}
    }
  }
  const readingRowsList = readingRows(facts)
  const writing = writingView(facts)
  const rows = changeRows(facts)
  const sheet = factSheet(facts, day, context)
  const moved = rows.some((row) => row.trend === 'up' || row.trend === 'down')
  const writingPart = writingSection(writing, day)
  const tomorrow = moved || writing ? tomorrowView({ rows: readingRowsList, plan: context.plan ?? [] }) : null
  const tomorrowLine = tomorrow ? phrase('tomorrow', tomorrow.facts, day) : ''
  const tomorrowLink = tomorrow?.link ? phrase('planLink', tomorrow.link, day) : ''
  const names = changedNames(rows)
  const headline = !sheet.quiet ? headlineFor(readingRowsList, day) : ''
  const title = headline || phrase('title', { ...sheet, ...names, type: typeLabel(names.improved[0] ?? names.recurring[0]) }, day)
  const changeLead = phrase('changeLead', {
    improved: names.improved,
    recurring: names.recurring,
    improvedNames: formatNames(names.improved),
    recurringNames: formatNames(names.recurring)
  }, day)
  const observations = [phrase('opening', sheet, day), phrase('attempts', sheet, day)].filter(Boolean)
  const summaryLines = [writingPart?.lines[0], tomorrowLine].filter(Boolean)
  return {
    day,
    dateLabel: formatEntryDate(day),
    weekday: weekdayName(day),
    title,
    observations,
    notes: memoryNotes(facts, memoriesById, day),
    writing: writingPart,
    tomorrow: { line: tomorrowLine, link: tomorrowLink },
    summaryLines: summaryLines.length ? summaryLines : observations.slice(0, 2),
    changes: names,
    changeLead,
    mood: context.mood ?? { ...moodSignals(rows), streak: context.streak ?? 0 }
  }
}

/**
 * The closing line above the open plan items (`items` from nextPractice), or ''
 * when there is nothing to suggest. Worded for `day` like any other fact.
 */
export function practiceLead(items, day) {
  const list = Array.isArray(items) ? items : []
  return phrase('practice', { count: list.length, label: list[0]?.label }, day)
}

/** Study-plan items still open, as practice suggestions. */
export function nextPractice(snapshot) {
  const items = Array.isArray(snapshot?.items) ? snapshot.items : []
  return items
    .filter((item) => item && !item.done)
    .map((item) => {
      const probe = item.skillProbe ?? item.skill_probe
      const skillKey = typeof probe === 'string' ? probe : probe?.skillKey
      const kind = typeof probe === 'object' ? PROBE_PHRASES[probe?.probeKind] : ''
      return {
        id: String(item.id),
        skillKey: String(skillKey || ''),
        label: [shortSkill(skillKey), kind].filter(Boolean).join(' · '),
        why: String(item.whyText || item.why_text || ''),
        minutes: asNumber(item.estimatedMinutes ?? item.estimated_minutes)
      }
    })
}
