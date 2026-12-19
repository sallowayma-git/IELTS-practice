import { formatUiDate, formatUiNumber, t, uiLocale } from '../../i18n/index.js'
/**
 * 札记 weekly reports — schema v3 narrative + typed data blocks, with the
 * schema v2 remote reports and local v2 digests read-only for history.
 *
 * The host computes every number (crates/ielts-domain/src/weekly_report.rs and
 * the block skills); this module only picks, labels and formats them, and
 * shapes each chart's series. Nothing here adds, averages or compares: a value
 * the page shows is a value the block's data or the report's fact map carries.
 * The title is the report's `displayTitle`, never derived here.
 */
import { formatJournalDate } from '../agent-console/format.js'

const weekdays = () => [t('notebook.sun'), t('notebook.mon'), t('notebook.tue'), t('notebook.wed'), t('notebook.thu'), t('notebook.fri'), t('notebook.sat')]

export const BLOCK_HEADINGS = {
  get volume() { return t('notebook.practice-volume') },
  get accuracy() { return t('notebook.reading-accuracy') },
  get question_types() { return t('notebook.question-types') },
  get repeated_misses() { return t('notebook.repeated-mistakes') },
  get redo_progress() { return t('notebook.retakes') },
  get writing_bands() { return t('notebook.writing-bands') },
  get coach_signals() { return t('notebook.coach-feedback') },
  get next_week_plan() { return t('notebook.next-practice') }
}

export const STATE_LINES = {
  live: { get text() { return t('notebook.this-week-is-in-progress-the-full') }, settings: false },
  final_no_ai: { get text() { return t('notebook.this-week-has-practice-data-only-set') }, settings: true },
  narrative_failed: { get text() { return t('notebook.the-weekly-ai-summary-couldn-t-be') }, settings: false }
}

const MEMORY_ACTIONS = {
  get ADD() { return t('notebook.added') },
  get REINFORCE() { return t('notebook.confirmed-again') },
  get REFINE() { return t('notebook.refined') },
  get IMPROVE() { return t('notebook.improving') },
  get REGRESS() { return t('notebook.declined') },
  get CONTRADICT() { return t('notebook.contradicted') },
  get SUPERSEDE() { return t('notebook.replaced') },
  get ARCHIVE() { return t('notebook.archived') }
}

function count(value) {
  const number = Number(value)
  return Number.isFinite(number) ? number : 0
}

function list(value) {
  return Array.isArray(value) ? value : []
}

function text(value) {
  return String(value ?? '').trim()
}

/** A fraction from the host (0.75) as the page writes it (75%). */
export function percent(rate) {
  return rate === null || rate === undefined || !Number.isFinite(Number(rate)) ? '—' : `${Math.round(Number(rate) * 100)}%`
}

/** A band as the host wrote it: 6.5 stays 6.5, 7 stays 7. */
function band(value) {
  return String(count(value))
}

/**
 * One v3 fact as the page writes it. The host decides the unit (`format`);
 * this only writes it: percent is an integer percent, minutes carries 分钟,
 * band and number keep the host's value (6.5 stays 6.5, integers stay integers).
 */
export function weeklyFactValue(fact) {
  const value = fact?.value
  if (value === null || value === undefined || value === '') return ''
  const number = Number(value)
  if (!Number.isFinite(number)) return String(value)
  switch (String(fact?.format || '').toLowerCase()) {
    case 'percent':
      return `${Math.round(number * 100)}%`
    case 'minutes':
      return t('notebook.min-2', { p0: (number) })
    default:
      return String(number)
  }
}

/**
 * No HTML is interpreted. The only generated elements are text, strong, em,
 * code and citation buttons; raw HTML and Markdown links remain escaped text.
 * A `{{f:ID}}` token keeps the fact's label and provenance for the source note.
 */
export function weeklyTokens(value, facts = {}) {
  const chunks = String(value || '').split(/(\{\{[fq]:[^{}]+\}\}|\*\*[^*]+\*\*|\*[^*]+\*|`[^`]+`)/g)
  return chunks.filter(Boolean).map((part) => {
    const ref = /^\{\{([fq]):([^{}]+)\}\}$/.exec(part)
    if (ref) {
      const fact = facts[ref[2]]
      return fact
        ? {
            tag: 'ref',
            text: weeklyFactValue(fact),
            id: ref[2],
            source: fact.source,
            label: fact.label || '',
            provenance: fact.provenance || {}
          }
        : { tag: 'span', text: '' }
    }
    if (part.startsWith('**') && part.endsWith('**')) return styledToken('strong', part.slice(2, -2), facts)
    if (part.startsWith('*') && part.endsWith('*')) return styledToken('em', part.slice(1, -1), facts)
    if (part.startsWith('`') && part.endsWith('`')) return styledToken('code', part.slice(1, -1), facts)
    return { tag: 'span', text: part }
  })
}

function styledToken(tag, inner, facts) {
  return { tag, inner, text: weeklyTokens(inner, facts).map((token) => token.text).join('') }
}

export const weeklyText = (value, facts) => weeklyTokens(value, facts).map((token) => token.text).join('')

/** The Chinese name of a fact's source, for citation notes. */
export function weeklyFactLabel(fact = {}) {
  if (text(fact.label)) return text(fact.label)
  if (text(fact.provenance?.label)) return text(fact.provenance.label)
  const key = String(fact.source || '').split('/').at(-1)
  return BLOCK_HEADINGS[key] || (key === 'soul' ? t('notebook.learner-profile') : t('notebook.practice-history'))
}

export function weeklyTarget(target) {
  const key = String(target?.key || '')
  if (!/^[\p{L}\p{N}_.-]{1,160}$/u.test(key)) return null
  if (target.type === 'asset') return `/reading/${encodeURIComponent(key)}`
  if (target.type === 'kind') return { path: '/', query: { view: 'browse', kind: libraryKind(key) } }
  if (target.type === 'writing' && ['task1', 'task2'].includes(key)) return { path: '/writing', query: { taskType: key } }
  return null
}

// Weekly targets carry domain skill keys ("reading.tfng"); library cards use
// the seven stable display tags. This mirrors `classify_question_kinds` in
// crates/ielts-db/src/reading/question_kinds.rs so a link always filters.
function libraryKind(key) {
  const skill = String(key || '').replace(/^reading\./, '')
  const aliases = {
    tfng: 'judgement',
    yng: 'judgement',
    ynng: 'judgement',
    true_false_not_given: 'judgement',
    yes_no_not_given: 'judgement',
    matching_headings: 'heading_match',
    matching_information: 'paragraph_match',
    matching_features: 'matching',
    matching_sentence_endings: 'matching',
    classification: 'matching',
    short_answer: 'completion'
  }
  return aliases[skill] || (skill.endsWith('_completion') ? 'completion' : skill)
}

/** "10/5" and its weekday "一" for a "YYYY-MM-DD" day. */
export function dayTick(day) {
  const match = /^(\d{4})-(\d{2})-(\d{2})$/.exec(String(day || ''))
  if (!match) return { short: String(day || ''), weekday: '' }
  const weekday = new Date(Date.UTC(Number(match[1]), Number(match[2]) - 1, Number(match[3]))).getUTCDay()
  return { short: `${Number(match[2])}/${Number(match[3])}`, weekday: weekdays()[weekday] }
}

/** The viewer's local calendar day ("YYYY-MM-DD") of an instant, or ''. */
function localDay(time) {
  if (Number.isNaN(time.getTime())) return ''
  const pad = (value) => String(value).padStart(2, '0')
  return `${time.getFullYear()}-${pad(time.getMonth() + 1)}-${pad(time.getDate())}`
}

/**
 * The window's local days. The start instant is exclusive, so the first day is
 * the one just after it (as the host's week facts count it).
 */
export function windowDays(windowStart, windowEnd) {
  const start = new Date(Date.parse(String(windowStart || '')) + 1000)
  return { startDay: localDay(start), endDay: localDay(new Date(String(windowEnd || ''))) }
}

function formatWeeklyDay(day, showYear = true) {
  if (!/^\d{4}-\d{2}-\d{2}$/.test(day || '')) return formatJournalDate(day)
  return formatUiDate(`${day}T00:00:00Z`, {
    day: 'numeric',
    month: uiLocale.value === 'en-US' ? 'short' : 'long',
    year: showYear ? 'numeric' : undefined,
    timeZone: 'UTC'
  })
}

/** Include the year once for dates within the same calendar year. */
export function formatWindowRange(startDay, endDay) {
  if (startDay === endDay) return formatWeeklyDay(startDay)
  const sameYear = String(startDay).slice(0, 4) === String(endDay).slice(0, 4)
  const english = uiLocale.value === 'en-US'
  return `${formatWeeklyDay(startDay, !sameYear || !english)} – ${formatWeeklyDay(endDay, !sameYear || english)}`
}

function stat(label, value, delta = '') {
  return { label, value: String(value), delta }
}

function previousNote(previous, field, unit = '') {
  return previous ? t('notebook.last-week', { p0: (count(previous[field])), p1: (unit) }) : ''
}

function dayAria(title, days, describe) {
  return `${title}：${days.map((day) => `${day.label} ${describe(day)}`).join('；')}`
}

function volumeBlock(data) {
  const previous = data.previous || null
  const estimates = count(data.offlineEstimates)
  const writingNote = [
    estimates > 0 ? t('notebook.offline-estimates', { p0: estimates }) : '',
    previousNote(previous, 'writingEssays', t('notebook.passages-2'))
  ].filter(Boolean).join(' · ')
  const days = list(data.perDay).map((entry) => ({
    day: String(entry.day || ''),
    label: formatWeeklyDay(entry.day, false),
    tick: dayTick(entry.day),
    values: [count(entry.reading), count(entry.writing)],
    gap: false
  }))
  const max = Math.max(1, ...days.map((day) => day.values[0] + day.values[1]))
  return {
    stats: [
      stat(t('notebook.reading'), data.readingSessions != null ? t('notebook.sets-single-passages', { p0: (count(data.readingSuites)), p1: (count(data.readingSingles)) }) : t('notebook.passages', { p0: (count(data.readingAttempts)) }), previousNote(previous, 'readingAttempts', t('notebook.passages-2'))),
      stat(t('notebook.writing'), t('notebook.passages', { p0: (count(data.writingEssays)) }), writingNote),
      stat(t('notebook.practice-days'), t('notebook.days', { p0: (count(data.activeDays)) }), previousNote(previous, 'activeDays', t('notebook.days-2'))),
      stat(t('notebook.time-spent-reading'), t('notebook.min-2', { p0: (count(data.minutes)) }), previousNote(previous, 'minutes', t('notebook.min-3')))
    ],
    chart: days.length ? {
      kind: 'dayBars',
      max,
      days,
      legend: [{ get label() { return t('notebook.reading') }, tone: 'ink' }, { get label() { return t('notebook.writing') }, tone: 'accent' }],
      ariaLabel: dayAria(t('notebook.daily-practice'), days, (day) => t('notebook.reading-writing', { p0: (day.values[0]), p1: (day.values[1]) }))
    } : null
  }
}

function accuracyBlock(data) {
  const previous = data.previous || null
  const days = list(data.perDay).map((entry) => {
    const answered = count(entry.answered)
    const rate = entry.rate === null || entry.rate === undefined ? null : count(entry.rate)
    return {
      day: String(entry.day || ''),
      label: formatWeeklyDay(entry.day, false),
      tick: dayTick(entry.day),
      values: rate === null ? [] : [rate],
      gap: rate === null,
      note: rate === null ? t('notebook.no-questions-attempted') : t('notebook.correct', { p0: (count(entry.correct)), p1: (answered), p2: (percent(rate)) })
    }
  })
  const stats = [
    stat(t('notebook.accuracy'), percent(data.rate), previous ? t('notebook.last-week-2', { p0: (percent(previous.rate)) }) : ''),
    stat(t('notebook.correct-answers'), `${count(data.correct)} / ${count(data.answered)}`, previous ? t('notebook.last-week-3', { p0: (count(previous.correct)), p1: (count(previous.answered)) }) : '')
  ]
  if (count(data.blank) > 0) stats.push(stat(t('notebook.unanswered-2'), t('notebook.questions', { p0: (count(data.blank)) }), t('notebook.total', { p0: (count(data.total)) })))
  return {
    stats,
    chart: days.length ? {
      kind: 'dayBars',
      max: 1,
      days,
      legend: [],
      ariaLabel: dayAria(t('notebook.daily-accuracy'), days, (day) => day.note)
    } : null
  }
}

function questionTypesBlock(data) {
  const rows = list(data.types).map((type) => ({
    key: String(type.qtype || ''),
    label: text(type.label),
    part: count(type.wrong),
    total: count(type.answered),
    text: t('notebook.incorrect', { p0: (count(type.wrong)), p1: (count(type.answered)) }),
    note: t('notebook.passages-3', { p0: (count(type.passages)) })
  }))
  return {
    rows: [],
    chart: rows.length ? {
      kind: 'hBars',
      max: Math.max(1, ...rows.map((row) => row.total)),
      rows,
      ariaLabel: t('notebook.incorrect-answers-by-question-type', {
        p0: rows.map(({ label, part, total }) => t('notebook.incorrect-question-type-count', {
          label, wrong: formatUiNumber(part), total: formatUiNumber(total)
        })).join(t('notebook.chart-item-separator'))
      })
    } : null
  }
}

function repeatedMissesBlock(data) {
  const across = list(data.acrossPassages).map((entry) => ({
    key: `type:${entry.qtype}`,
    text: t('notebook.incorrect-across-passages', { p0: (text(entry.label)), p1: (count(entry.passages)), p2: (count(entry.wrong)) })
  }))
  const same = list(data.sameQuestion).map((entry) => ({
    key: `question:${entry.assetId}:${entry.question}`,
    text: t('notebook.incorrect-on-attempts', { p0: (text(entry.title)), p1: (text(entry.question)), p2: (count(entry.attempts)) })
  }))
  return { rows: [...across, ...same] }
}

function labels(value) {
  return list(value).map(text).filter(Boolean).join('、')
}

function redoBlock(data) {
  const fixed = count(data.fixed)
  const still = count(data.stillWrong)
  const newly = count(data.newlyWrong)
  const segments = [
    { get label() { return t('notebook.corrected') }, value: fixed, tone: 'success' },
    { get label() { return t('notebook.still-incorrect') }, value: still, tone: 'warning' },
    { get label() { return t('notebook.newly-incorrect') }, value: newly, tone: 'danger' }
  ]
  const rows = list(data.items).map((item) => ({
    key: `${item.assetId}:${item.day}`,
    text: [
      `「${text(item.title)}」${dayTick(item.day).short}`,
      labels(item.fixed) && t('notebook.corrected-2', { p0: (labels(item.fixed)) }),
      labels(item.stillWrong) && t('notebook.still-incorrect-2', { p0: (labels(item.stillWrong)) }),
      labels(item.newlyWrong) && t('notebook.newly-incorrect-2', { p0: (labels(item.newlyWrong)) })
    ].filter(Boolean).join('　')
  }))
  return {
    stats: [stat(t('notebook.retakes'), t('notebook.passages', { p0: (count(data.redos)) })), ...segments.map((segment) => stat(segment.label, t('notebook.questions', { p0: (segment.value) })))],
    rows,
    chart: fixed + still + newly > 0 ? {
      kind: 'stackBar',
      total: fixed + still + newly,
      segments,
      ariaLabel: t('notebook.retake-results', {
        p0: segments.map(({ label, value }) => {
          const countText = t(value === 1 ? 'notebook.question-count-one' : 'notebook.questions', { p0: formatUiNumber(value) })
          return `${label} ${countText}`
        }).join(t('notebook.chart-item-separator'))
      })
    } : null
  }
}

function writingBlock(data, examples) {
  const previous = data.previous || null
  const essays = list(data.essays)
  const points = essays.map((essay, index) => ({
    key: `${essay.day}:${index}`,
    label: dayTick(essay.day).short,
    value: count(essay.band),
    note: `${text(essay.taskType)} ${band(essay.band)}`
  }))
  const stats = [
    stat(t('notebook.average'), band(data.average), previous ? t('notebook.last-week-essays', { p0: (band(previous.average)), p1: (count(previous.essays)) }) : ''),
    stat(t('notebook.highest'), band(data.best)),
    stat(t('notebook.essays-2'), t('notebook.passages', { p0: (essays.length) }))
  ]
  const weakest = data.weakest
  return {
    stats,
    examples,
    rows: weakest ? [{ key: `weakest:${weakest.criterion}`, text: t('notebook.appeared-among-the-two-lowest-criteria-times', { p0: (text(weakest.label)), p1: (count(weakest.timesLowest)) }) }] : [],
    chart: points.length ? {
      kind: 'bandLine',
      min: 4,
      max: 9,
      points,
      ariaLabel: t('notebook.scores-by-essay', { p0: (points.map((point) => `${point.label} ${point.note}`).join('；')) })
    } : null
  }
}

function coachBlock(data) {
  return {
    stats: [stat(t('notebook.practice-with-coach'), t('notebook.sessions', { p0: (count(data.attempts)) })), stat(t('notebook.follow-up-questions'), t('notebook.sessions', { p0: (count(data.reasks)) }))],
    tags: list(data.feedback).map((entry) => ({ key: String(entry.kind || ''), text: `${text(entry.label)} × ${count(entry.count)}` }))
  }
}

function planBlock(data, examples) {
  const items = list(data.items).map((item, index) => ({
    key: String(item.skillKey || index),
    label: text(item.label),
    probeLabel: text(item.probeLabel),
    minutes: count(item.minutes),
    link: examples[index]?.link || null
  }))
  return { plan: { items, totalMinutes: count(data.totalMinutes) } }
}

const BUILDERS = {
  volume: volumeBlock,
  accuracy: accuracyBlock,
  question_types: questionTypesBlock,
  repeated_misses: repeatedMissesBlock,
  redo_progress: redoBlock,
  writing_bands: writingBlock,
  coach_signals: coachBlock,
  next_week_plan: planBlock
}

function readExamples(value) {
  return list(value)
    .filter((example) => example?.link?.name)
    .map((example, index) => ({
      key: `${index}:${example.label}`,
      label: text(example.label),
      detail: text(example.detail),
      link: { name: String(example.link.name), params: { ...(example.link.params || {}) }, ...(example.link.query ? { query: { ...example.link.query } } : {}) }
    }))
}

/**
 * One block as the page lays it out, or null for a kind this page does not
 * know. A block carries no prose of its own (the narrative is the only prose).
 */
export function buildBlock(block) {
  const build = BUILDERS[block?.kind]
  if (!build) return null
  const examples = readExamples(block.examples)
  const view = build(block.data && typeof block.data === 'object' ? block.data : {}, examples)
  return {
    id: String(block.id || block.kind),
    kind: block.kind,
    heading: BLOCK_HEADINGS[block.kind],
    stats: [],
    rows: [],
    tags: [],
    chart: null,
    plan: null,
    ...view
  }
}

function memoryChanges(value) {
  return list(value)
    .map((change) => ({
      key: `${change.action}:${change.memoryId}`,
      action: MEMORY_ACTIONS[String(change.action || '').toUpperCase()] || '',
      statement: text(change.statement).replace(/[。．.!！?？\s]+$/u, '')
    }))
    .filter((change) => change.action && change.statement)
}

const GROUP_TITLES = { get changes() { return t('notebook.changes') }, get nextSteps() { return t('notebook.next-steps') }, get strengths() { return t('notebook.strengths') }, get weaknesses() { return t('notebook.areas-to-improve') } }

function narrativeGroups(narrative) {
  return Object.entries(GROUP_TITLES)
    .map(([key, title]) => ({
      key,
      title,
      items: list(narrative?.[key])
        .map((item) => typeof item === 'string'
          ? { text: item, route: null }
          : { text: text(item?.text), route: weeklyTarget(item?.target) })
        .filter((item) => item.text)
    }))
    .filter((group) => group.items.length)
}

function plainFirstSentence(value) {
  return value.split(/[。！？!?]/)[0] || ''
}

// The card's points are narrative sentences that cite facts, in group order.
function narrativePoints(groups, facts) {
  const points = []
  for (const group of groups) {
    for (const item of group.items) {
      if (!/\{\{[fq]:/.test(item.text)) continue
      const point = weeklyText(item.text, facts)
      if (point && !points.includes(point)) points.push(point)
      if (points.length === 2) return points
    }
  }
  return points
}

function reportPracticeCount(facts) {
  const countValue = Number(facts['volume.total']?.value)
  return Number.isFinite(countValue) ? countValue : null
}

/**
 * One weekly report as a notebook entry, or null when it has nothing to show.
 *
 * v3: `title` is `displayTitle` verbatim (Rust owns the one derivation);
 * `paragraphs` are the narrative's raw fact-placeholder paragraphs (WeeklyText
 * turns them into prose with clickable citations), `body` is the same text
 * rendered plain for summaries, and `groups` are the actionable lines with
 * their routes. `blocks` are the typed data appendix. A state other than a
 * complete `final` (or a final without a body) carries no narrative at all.
 * Anything that is not a schema v3 report is not a report: null.
 */
export function buildWeeklyReport(report) {
  const window = text(report?.window)
  const { startDay, endDay } = windowDays(report?.windowStart, report?.windowEnd)
  if (!window || !startDay || !endDay) return null
  if (report?.schemaVersion !== 3) return null
  const state = String(report?.state || '')
  const blocks = list(report?.blocks).map(buildBlock).filter(Boolean)
  const narrative = state === 'final' && report?.narrative && typeof report.narrative === 'object'
    ? report.narrative
    : null
  const paragraphs = narrative ? list(narrative.body).map(text).filter(Boolean) : []
  const facts = report?.facts && typeof report.facts === 'object' ? report.facts : {}
  const body = paragraphs.map((line) => weeklyText(line, facts))
  const hasNarrative = body.length > 0
  const groups = hasNarrative ? narrativeGroups(narrative) : []
  if (!blocks.length && !hasNarrative) return null
  return {
    key: `${state === 'live' ? 'live' : 'week'}:${window}`,
    window,
    state,
    startDay,
    endDay,
    dateLabel: formatWindowRange(startDay, endDay),
    title: String(report?.displayTitle ?? ''),
    facts,
    paragraphs,
    body,
    groups,
    askUser: hasNarrative && narrative.askUser && typeof narrative.askUser === 'object' ? narrative.askUser : null,
    firstSentence: hasNarrative ? plainFirstSentence(body[0]) : '',
    points: hasNarrative ? narrativePoints(groups, facts) : [],
    practiceCount: reportPracticeCount(facts),
    stateLine: STATE_LINES[state] || null,
    blocks,
    memoryChanges: memoryChanges(report?.memoryChanges)
  }
}

/**
 * The weekly entries in page order: this week's live report first, then the
 * finished weeks newest first.
 */
export function weeklyEntries(current, persisted) {
  const finished = list(persisted).map(buildWeeklyReport).filter(Boolean)
  const ordered = [...finished]
    .sort((left, right) => right.endDay.localeCompare(left.endDay) || right.window.localeCompare(left.window))
  const live = current ? buildWeeklyReport(current) : null
  const fresh = live && !ordered.some((entry) => entry.window === live.window)
  return fresh ? [live, ...ordered] : ordered
}

export function weekThursday(week) {
  const match = /^(\d{4})-W(\d{2})$/.exec(week?.window || '')
  if (!match) return new Date(`${week?.startDay}T00:00:00Z`)
  const jan4 = new Date(Date.UTC(Number(match[1]), 0, 4))
  jan4.setUTCDate(jan4.getUTCDate() - (jan4.getUTCDay() + 6) % 7 + (Number(match[2]) - 1) * 7 + 3)
  return jan4
}

export const weeklyMonth = (week) => weekThursday(week).toISOString().slice(0, 7)

// Global numbering by window start: the first generated week is 1, and switching
// months never renumbers a card. Newest first, like the report list.
export function weeklySequence(weeks) {
  return [...list(weeks)]
    .sort((left, right) => String(left.startDay).localeCompare(right.startDay) || String(left.window).localeCompare(right.window))
    .map((week, index) => ({ ...week, sequence: index + 1 }))
    .reverse()
}

export function weeklyMonthSlots(weeks, month) {
  if (!/^\d{4}-(0[1-9]|1[0-2])$/.test(String(month || ''))) return []
  const date = new Date(`${month}-01T00:00:00Z`)
  const slots = []
  while (date.toISOString().startsWith(month)) {
    if (date.getUTCDay() === 4) {
      const day = date.toISOString().slice(0, 10)
      const week = list(weeks).find((entry) => weekThursday(entry).toISOString().slice(0, 10) === day) || null
      slots.push({ day, week })
    }
    date.setUTCDate(date.getUTCDate() + 1)
  }
  return slots
}
