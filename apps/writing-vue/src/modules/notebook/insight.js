/**
 * Daily insight rules: what a journal day's facts mean. Pure functions over
 * plain objects: no Vue, no I/O, no wording. phrasing.js decides how each
 * result is said; this file decides what it is.
 *
 * The only input is what the host writes (ielts-db `journal.rs`): `skillDeltas`
 * (each already classified by the host as improving / recurring / steady) and
 * `writingEvalSummary` (count and average band).
 */
import { formatSkillKey } from '../agent-console/format.js'

/** The host's trend vocabulary for a skill delta, in the row vocabulary. */
const SKILL_TRENDS = { improving: 'up', recurring: 'down', steady: 'flat' }

function num(value) {
  if (value === null || value === undefined || value === '') return null
  const number = Number(value)
  return Number.isFinite(number) ? number : null
}

/** Half-band precision: an average is never shown with more digits than a half band. */
function halfBand(value) {
  return Math.round(value * 2) / 2
}

/** "6.5" or "7": a whole band has no decimal point. */
function formatBand(value) {
  return Number.isInteger(value) ? String(value) : value.toFixed(1)
}

/** A skill key as a short Chinese label ("reading.tfng" -> "判断题"). */
export function shortSkill(skillKey) {
  const parts = formatSkillKey(skillKey).split('·').map((part) => part.trim()).filter(Boolean)
  return (parts.length > 1 ? parts.slice(1) : parts).join('·')
}

const strongestFirst = (left, right) => Math.abs(right.move) - Math.abs(left.move)

/**
 * Every skill delta as a change row. The host already classified the trend
 * (ielts-db journal `skill_trend`); a missing trend is never re-derived from
 * the raw delta here, so a stale value cannot resurrect a fake improvement.
 */
function skillRows(facts) {
  const deltas = Array.isArray(facts?.skillDeltas) ? facts.skillDeltas : []
  return deltas
    .filter((item) => String(item?.skillKey || ''))
    .map((item) => {
      const skillKey = String(item.skillKey)
      return {
        skillKey,
        kind: skillKey.split('.')[1] || '',
        zh: shortSkill(skillKey),
        trend: SKILL_TRENDS[String(item.trend || '').toLowerCase()] || 'insufficient',
        // Only used to order the strongest move first; never worded.
        move: num(item.delta) ?? 0
      }
    })
}

/** One row per reading question kind, strongest move first; a kind listed twice counts once. */
export function readingRows(facts) {
  const seen = new Set()
  return skillRows(facts)
    .filter((row) => row.skillKey.startsWith('reading.') && row.kind)
    .sort(strongestFirst)
    .filter((row) => !seen.has(row.kind) && seen.add(row.kind))
}

/**
 * Every row the change lead may name: the reading rows plus the other skills
 * (writing). Sorted strongest first so the heading names the biggest move.
 */
export function changeRows(facts) {
  const others = skillRows(facts).filter((row) => !row.skillKey.startsWith('reading.'))
  return [...readingRows(facts), ...others].sort(strongestFirst)
}

/** A raw average as a display band; a non-positive value is never a band. */
function bandOf(value) {
  const band = num(value)
  return band !== null && band > 0 ? formatBand(halfBand(band)) : null
}

/** The day's finished writing evaluations; null when nothing was written. */
export function writingView(facts) {
  const summary = facts?.writingEvalSummary
  const count = num(summary?.completed) ?? 0
  return count > 0 ? { count, band: bandOf(summary.averageBand) } : null
}

/** The headline's facts: the best reading gain and the worst reading loss. */
export function headlineFacts(rows) {
  const up = rows.find((row) => row.trend === 'up')
  const down = rows.find((row) => row.trend === 'down')
  return { up: up?.zh || '', down: down?.zh || '' }
}

/**
 * The one suggestion for tomorrow: a sliding reading kind, else keep the
 * rhythm. `plan` is the open study-plan items (compose.js nextPractice).
 */
export function tomorrowView({ rows, plan = [] }) {
  const slipping = rows.find((row) => row.trend === 'down')
  if (!slipping) return { facts: { key: 'keep' }, link: null }
  const link = plan.find((item) => item.skillKey && String(item.skillKey).split('.').includes(slipping.kind))
  return { facts: { key: 'readingDown', name: slipping.zh }, link: link ? { label: link.label } : null }
}

/** Up and down movements for the mood. */
export function moodSignals(rows) {
  return {
    up: rows.filter((row) => row.trend === 'up').length,
    down: rows.filter((row) => row.trend === 'down').length
  }
}

/** Chinese names of the skills that went up / down, for the pills. */
export function changedNames(rows) {
  const names = (trend) => rows.filter((row) => row.trend === trend).map((row) => row.zh)
  return { improved: names('up'), recurring: names('down') }
}
