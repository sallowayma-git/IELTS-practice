// Pure data layer for the dictation mistake book: rows, facets, filters, grouping.
import { practiceDay } from '../../../utils/practice-day.js'

export const LATEST_SESSION = '__latest__'
export const MODE_IDS = ['dictation', 'listen_choice', 'word_choice', 'recall']
export const EMPTY_FILTERS = Object.freeze({ dates: [], lists: [], counts: [], modes: [], query: '' })

const pad = n => String(n).padStart(2, '0')

/** Omitted offset uses the calendar's rules at the incident. */
export function localDate(instant, utcOffsetMinutes) {
  if (utcOffsetMinutes == null) return practiceDay(instant)
  const ms = Date.parse(instant)
  if (Number.isNaN(ms)) return ''
  const shifted = new Date(ms + utcOffsetMinutes * 60000)
  return `${shifted.getUTCFullYear()}-${pad(shifted.getUTCMonth() + 1)}-${pad(shifted.getUTCDate())}`
}

function dayNumber(date) {
  const [y, m, d] = date.split('-').map(Number)
  return Date.UTC(y, m - 1, d) / 86400000
}

/** Label for a local date: today / yesterday / day before, MM-DD, or YYYY-MM-DD. `words` supplies the three names. */
export function dateLabel(date, today, words = {}) {
  const ago = dayNumber(today) - dayNumber(date)
  const named = [words.today, words.yesterday, words.dayBefore][ago]
  if (ago >= 0 && ago <= 2 && named) return named
  return date.slice(0, 4) === today.slice(0, 4) ? date.slice(5) : date
}

/** Join mistakes with their vocabulary item; mistakes whose word no longer exists are dropped. */
export function buildRows(mistakes, items, utcOffsetMinutes) {
  const byId = new Map((items || []).map(item => [item.id, item]))
  const rows = []
  for (const mistake of mistakes || []) {
    const item = byId.get(mistake.itemId)
    if (!item) continue
    rows.push({ ...mistake, item, term: item.term || '', date: localDate(mistake.lastWrongAt, utcOffsetMinutes) })
  }
  return rows
}

export function latestDate(rows) {
  return rows.reduce((max, row) => (row.date > max ? row.date : max), '')
}

function tally(values) {
  const counts = new Map()
  for (const value of values) counts.set(value, (counts.get(value) ?? 0) + 1)
  return counts
}

const options = (counts, order) => order(counts).map(([value, count]) => ({ value, count }))
const byKeyDesc = counts => [...counts].sort((a, b) => (a[0] < b[0] ? 1 : -1))
const byNumberAsc = counts => [...counts].sort((a, b) => a[0] - b[0])

/** Option lists with counts. Dates start with the "latest session" pseudo option. */
export function buildFacets(rows) {
  const dateCounts = tally(rows.map(row => row.date))
  const latest = latestDate(rows)
  const dates = options(dateCounts, byKeyDesc)
  if (latest) dates.unshift({ value: LATEST_SESSION, count: dateCounts.get(latest) })
  const listCounts = tally(rows.filter(row => row.listId).map(row => row.listId))
  const modeCounts = tally(rows.map(row => row.practiceMode).filter(Boolean))
  return {
    dates,
    lists: options(listCounts, counts => [...counts].sort((a, b) => b[1] - a[1])),
    counts: options(tally(rows.map(row => row.wrongCount)), byNumberAsc),
    modes: MODE_IDS.filter(mode => modeCounts.has(mode)).map(mode => ({ value: mode, count: modeCounts.get(mode) }))
  }
}

function dateWanted(filters, latest) {
  const wanted = new Set(filters.dates.map(value => (value === LATEST_SESSION ? latest : value)))
  return row => !wanted.size || wanted.has(row.date)
}

function pick(selected, read) {
  const set = new Set(selected)
  return row => !set.size || set.has(read(row))
}

export function applyFilters(rows, filters) {
  const query = filters.query.trim().toLowerCase()
  const checks = [
    dateWanted(filters, latestDate(rows)),
    pick(filters.lists, row => row.listId),
    pick(filters.counts, row => row.wrongCount),
    pick(filters.modes, row => row.practiceMode),
    row => !query || row.term.toLowerCase().includes(query)
  ]
  return rows.filter(row => checks.every(check => check(row)))
}

function keepValid(selected, options) {
  const valid = new Set(options.map(option => option.value))
  return selected.filter(value => valid.has(value))
}

/** Drop selected filter values that no longer exist in the facets (the latest-session token survives). */
export function pruneFilters(filters, facets) {
  return {
    ...filters,
    dates: keepValid(filters.dates, facets.dates),
    lists: keepValid(filters.lists, facets.lists),
    counts: keepValid(filters.counts, facets.counts),
    modes: keepValid(filters.modes, facets.modes)
  }
}

export function hasFilters(filters) {
  return Boolean(filters.query.trim()) || ['dates', 'lists', 'counts', 'modes'].some(key => filters[key].length)
}

/** Group rows by local date, newest day first; rows keep their incoming order inside a day. */
export function groupByDate(rows) {
  const groups = new Map()
  for (const row of rows) {
    if (!groups.has(row.date)) groups.set(row.date, [])
    groups.get(row.date).push(row)
  }
  return [...groups].sort((a, b) => (a[0] < b[0] ? 1 : -1)).map(([date, list]) => ({ date, rows: list }))
}

/** none | some | all for a group checkbox. */
export function selectionState(rows, selected) {
  const hit = rows.filter(row => selected.has(row.itemId)).length
  if (!hit) return 'none'
  return hit === rows.length ? 'all' : 'some'
}
