import assert from 'node:assert/strict'
import { test } from 'node:test'

const dir = new URL('../../../apps/writing-vue/src/modules/vocabulary/dictation-mistakes/', import.meta.url)
const facets = await import(new URL('mistakeFacets.js', dir))
const exporter = await import(new URL('mistakeExport.js', dir))
const view = await import(new URL('mistakeView.js', dir))

const items = ['apple', 'bank', 'cat', 'dog'].map(term => ({ id: term, term, definition: 'a; b; c', phonetic: '/x/' }))
const m = (itemId, lastWrongAt, extra = {}) => ({ itemId, wrongCount: 1, lastWrongAnswer: 'x', lastWrongAt, listId: 'L1', practiceMode: 'dictation', ...extra })
const mistakes = [
  m('apple', '2026-12-10T10:00:00Z'),
  m('bank', '2026-12-10T20:00:00Z', { wrongCount: 2, listId: 'L2', practiceMode: 'recall' }),
  m('cat', '2026-12-09T05:00:00Z'),
  m('ghost', '2026-12-09T05:00:00Z')
]

test('localDate honours the utc offset across midnight', () => {
  assert.equal(facets.localDate('2026-12-10T20:00:00Z', 0), '2026-12-10')
  assert.equal(facets.localDate('2026-12-10T20:00:00Z', 480), '2026-12-11')
  assert.equal(facets.localDate('2026-12-10T02:00:00Z', -300), '2026-12-09')
  assert.equal(facets.localDate('nope', 0), '')
})

test('mistake dates follow each desktop DST offset without a fixed-offset override', () => {
  globalThis.window = { __LAN_MODE__: true, __LAN_TIME_ZONE__: 'America/New_York' }
  try {
    const rows = facets.buildRows([m('apple', '2026-11-01T04:30:00Z'), m('bank', '2026-11-02T04:30:00Z')], items)
    assert.deepEqual(rows.map(row => row.date), ['2026-11-01', '2026-11-01'])
    assert.equal(facets.buildFacets(rows).dates[1].count, 2)
    assert.equal(facets.localDate(rows[1].lastWrongAt, 0), '2026-11-02')
  } finally {
    delete globalThis.window
  }
})

test('dateLabel names recent days and trims the year', () => {
  const words = { today: 'T', yesterday: 'Y', dayBefore: 'D' }
  assert.equal(facets.dateLabel('2026-12-10', '2026-12-10', words), 'T')
  assert.equal(facets.dateLabel('2026-12-09', '2026-12-10', words), 'Y')
  assert.equal(facets.dateLabel('2026-12-08', '2026-12-10', words), 'D')
  assert.equal(facets.dateLabel('2026-11-01', '2026-12-10', words), '11-01')
  assert.equal(facets.dateLabel('2025-11-01', '2026-12-10', words), '2025-11-01')
  assert.equal(facets.dateLabel('2026-12-11', '2026-12-10', words), '12-11')
})

test('rows drop mistakes whose word is gone; facets count and order', () => {
  const rows = facets.buildRows(mistakes, items, 0)
  assert.equal(rows.length, 3)
  const f = facets.buildFacets(rows)
  assert.deepEqual(f.dates, [
    { value: facets.LATEST_SESSION, count: 2 }, { value: '2026-12-10', count: 2 }, { value: '2026-12-09', count: 1 }
  ])
  assert.deepEqual(f.lists, [{ value: 'L1', count: 2 }, { value: 'L2', count: 1 }])
  assert.deepEqual(f.counts, [{ value: 1, count: 2 }, { value: 2, count: 1 }])
  assert.deepEqual(f.modes, [{ value: 'dictation', count: 2 }, { value: 'recall', count: 1 }])
})

test('filters AND across facets, OR inside one, latest session resolves to max date', () => {
  const rows = facets.buildRows(mistakes, items, 0)
  const run = patch => facets.applyFilters(rows, { ...facets.EMPTY_FILTERS, ...patch }).map(r => r.itemId)
  assert.deepEqual(run({ dates: [facets.LATEST_SESSION] }), ['apple', 'bank'])
  assert.deepEqual(run({ dates: ['2026-12-09'], lists: ['L1'] }), ['cat'])
  assert.deepEqual(run({ lists: ['L1', 'L2'] }), ['apple', 'bank', 'cat'])
  assert.deepEqual(run({ modes: ['recall'] }), ['bank'])
  assert.deepEqual(run({ counts: [2] }), ['bank'])
  assert.deepEqual(run({ query: ' AN ' }), ['bank'])
})

test('groups are newest day first and selection state is tri-valued', () => {
  const rows = facets.buildRows(mistakes, items, 0)
  const groups = facets.groupByDate(rows)
  assert.deepEqual(groups.map(g => g.date), ['2026-12-10', '2026-12-09'])
  assert.equal(facets.selectionState(groups[0].rows, new Set()), 'none')
  assert.equal(facets.selectionState(groups[0].rows, new Set(['apple'])), 'some')
  assert.equal(facets.selectionState(groups[0].rows, new Set(['apple', 'bank'])), 'all')
})

test('csv escapes quotes, commas, newlines and formula prefixes; starts with BOM', () => {
  assert.equal(exporter.csvCell('a,b'), '"a,b"')
  assert.equal(exporter.csvCell('say "hi"'), '"say ""hi"""')
  assert.equal(exporter.csvCell('l1\nl2'), '"l1\nl2"')
  assert.equal(exporter.csvCell('=1+1'), "'=1+1")
  assert.equal(exporter.csvCell(null), '')
  const rows = facets.buildRows(mistakes, items, 0).slice(0, 1)
  const csv = exporter.buildMistakeCsv(rows, ['h1', 'h2', 'h3', 'h4', 'h5', 'h6', 'h7', 'h8'], id => `T-${id}`)
  assert.equal(csv.charCodeAt(0), 0xFEFF)
  assert.equal(csv.split('\r\n')[1], 'apple,a; b; c,/x/,1,x,T-L1,2026-12-10T10:00:00Z,')
})

test('view toggles never hide both word and meaning', () => {
  let v = view.normalizeMistakeView(null)
  v = view.toggleMistakeView(v, 'showWord')
  assert.deepEqual(v, { showWord: false, showMeaning: true, showWrong: true })
  v = view.toggleMistakeView(v, 'showMeaning')
  assert.deepEqual(v, { showWord: true, showMeaning: false, showWrong: true })
  assert.equal(view.normalizeMistakeView({ showWord: false, showMeaning: false }).showMeaning, true)
  assert.equal(view.shortMeaning('a；b; c'), 'a；b')
})

const nav = await import(new URL('mistakeNav.js', dir))

test('pruneFilters keeps the latest token and drops stale values', () => {
  const rows = facets.buildRows(mistakes, items, 0)
  const f = facets.buildFacets(rows)
  const out = facets.pruneFilters({ ...facets.EMPTY_FILTERS, dates: [facets.LATEST_SESSION, '2020-01-01'], lists: ['L1', 'gone'], counts: [9], modes: ['recall'], query: 'q' }, f)
  assert.deepEqual(out.dates, [facets.LATEST_SESSION])
  assert.deepEqual(out.lists, ['L1'])
  assert.deepEqual(out.counts, [])
  assert.deepEqual(out.modes, ['recall'])
  assert.equal(facets.hasFilters(facets.EMPTY_FILTERS), false)
  assert.equal(facets.hasFilters(out), true)
})

test('csv guard also covers a leading minus', () => {
  assert.equal(exporter.csvCell('-1'), "'-1")
})

test('grid navigation is row aware across groups', () => {
  const mk = (...ids) => ({ rows: ids.map(itemId => ({ itemId })) })
  const groups = [mk('a', 'b', 'c', 'd', 'e'), mk('f', 'g')]
  const go = (id, key) => nav.navigate(groups, id, key, 3)?.itemId
  assert.equal(go('a', 'ArrowDown'), 'd')
  assert.equal(go('c', 'ArrowDown'), 'e')
  assert.equal(go('e', 'ArrowDown'), 'g')
  assert.equal(go('d', 'ArrowDown'), 'f')
  assert.equal(go('g', 'ArrowUp'), 'e')
  assert.equal(go('f', 'ArrowUp'), 'd')
  assert.equal(go('b', 'ArrowUp'), 'b')
  assert.equal(go('a', 'ArrowRight'), 'b')
  assert.equal(go('f', 'ArrowLeft'), 'e')
  assert.equal(go('c', 'Home'), 'a')
  assert.equal(go('c', 'End'), 'g')
  assert.equal(go('c', 'x'), undefined)
})
