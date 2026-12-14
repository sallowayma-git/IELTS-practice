import assert from 'node:assert/strict'
import { test } from 'node:test'
import {
  WORD_SORTERS,
  matchesBin,
  sortVocabRows,
  vocabCounts,
  vocabStatus
} from '../../../apps/writing-vue/src/modules/vocabulary/vocabListView.js'

const NOW = Date.parse('2026-11-14T12:00:00.000Z')
const HOUR = 60 * 60 * 1000
const DAY = 24 * HOUR

function iso(ms) {
  return new Date(ms).toISOString()
}

function word(id, { term = id, definition = '', createdAt = NOW - DAY, dueAt = null, lastReviewedAt = null, lapses = 0, lastGrade = 2 } = {}) {
  const neverReviewed = dueAt === null && lastReviewedAt === null
  return {
    id,
    term,
    normalizedTerm: term.toLowerCase(),
    definition,
    tags: [],
    createdAt: iso(createdAt),
    updatedAt: iso(createdAt),
    review: neverReviewed ? null : {
      stability: 5,
      difficulty: 5,
      intervalDays: 1,
      dueAt: dueAt === null ? null : iso(dueAt),
      lastReviewedAt: lastReviewedAt === null ? null : iso(lastReviewedAt),
      lastGrade,
      correctCount: 0,
      lapses
    }
  }
}

function freshWord(id, term, createdAt = NOW - DAY) {
  return word(id, { term, createdAt })
}

function dueWord(id, dueAt, term = id) {
  return word(id, { term, dueAt, lastReviewedAt: dueAt - DAY })
}

function scheduledWord(id, dueAt, term = id) {
  return word(id, { term, dueAt, lastReviewedAt: dueAt - 2 * DAY })
}

test('counts split reviewed-due words, never-reviewed words and the full total', () => {
  const invalid = word('invalid', { dueAt: NOW - DAY, lastReviewedAt: NOW - 2 * DAY })
  invalid.review.dueAt = 'not-a-date'
  const items = [
    dueWord('due-now', NOW - HOUR),
    dueWord('due-old', NOW - 2 * DAY),
    word('future', { dueAt: NOW + DAY, lastReviewedAt: NOW - DAY }),
    invalid,
    freshWord('fresh-a', 'alpha'),
    freshWord('fresh-b', 'beta')
  ]

  assert.deepEqual(vocabCounts(items, NOW), { total: 6, due: 2, fresh: 2 })
  assert.deepEqual(vocabStatus(items[0], NOW), 'due')
  assert.deepEqual(vocabStatus(items[2], NOW), 'scheduled')
  assert.deepEqual(vocabStatus(invalid, NOW), 'scheduled')
  assert.deepEqual(vocabStatus(items[4], NOW), 'fresh')
})

test('a word without a review is new and stays reviewable', () => {
  const unseen = freshWord('unseen', 'abandon')
  assert.equal(unseen.review, null)
  assert.equal(vocabStatus(unseen, NOW), 'fresh')
  assert.deepEqual(vocabCounts([unseen], NOW), { total: 1, due: 0, fresh: 1 })
})

test('the overview bin keeps new, due and each last grade apart', () => {
  const items = [
    freshWord('new', 'a'),
    word('forgot', { dueAt: NOW - HOUR, lastReviewedAt: NOW - DAY, lastGrade: 0 }),
    word('vague', { dueAt: NOW + DAY, lastReviewedAt: NOW - DAY, lastGrade: 1 }),
    word('easy', { dueAt: NOW + 9 * DAY, lastReviewedAt: NOW - DAY, lastGrade: 3 })
  ]
  const pick = bin => items.filter(item => matchesBin(item, bin, NOW)).map(item => item.id)
  assert.deepEqual(pick(''), ['new', 'forgot', 'vague', 'easy'])
  assert.deepEqual(pick('new'), ['new'])
  assert.deepEqual(pick('due'), ['forgot'])
  assert.deepEqual(pick(0), ['forgot'])
  assert.deepEqual(pick(1), ['vague'])
  assert.deepEqual(pick(2), [])
  assert.deepEqual(pick(3), ['easy'])
})

test('word sorters order by soonest due with new words last, most forgotten, and alphabet', () => {
  const items = [
    freshWord('new', 'zebra'),
    word('later', { term: 'mango', dueAt: NOW + 5 * DAY, lastReviewedAt: NOW - DAY, lapses: 1 }),
    word('soon', { term: 'apple', dueAt: NOW + DAY, lastReviewedAt: NOW - DAY, lapses: 4 })
  ]
  const order = sorter => [...items].sort(WORD_SORTERS[sorter]).map(item => item.id)
  assert.deepEqual(order('due'), ['soon', 'later', 'new'])
  assert.deepEqual(order('lapses'), ['soon', 'later', 'new'])
  assert.deepEqual(order('term'), ['soon', 'later', 'new'])
})

test('an overdue imported word is classified as due even without a last review date', () => {
  const imported = word('imported', { dueAt: NOW - DAY })
  assert.equal(vocabStatus(imported, NOW), 'due')
  assert.deepEqual(vocabCounts([imported], NOW), { total: 1, due: 1, fresh: 0 })
})

test('sortVocabRows orders due first, then fresh newest first, then scheduled, without reordering the input', () => {
  const items = [
    scheduledWord('scheduled-later', NOW + 10 * DAY),
    freshWord('fresh-old', 'old', NOW - 10 * DAY),
    dueWord('due-late', NOW - HOUR),
    freshWord('fresh-new', 'new', NOW - HOUR),
    scheduledWord('scheduled-soon', NOW + DAY),
    dueWord('due-early', NOW - 2 * HOUR)
  ]
  const original = items.slice()

  assert.deepEqual(
    sortVocabRows(items, NOW).map((item) => item.id),
    ['due-early', 'due-late', 'fresh-new', 'fresh-old', 'scheduled-soon', 'scheduled-later']
  )
  assert.deepEqual(items, original)
})

test('every helper leaves frozen inputs untouched', () => {
  const items = Object.freeze([
    dueWord('due', NOW - HOUR, 'Abandon'),
    freshWord('fresh', 'Meticulous')
  ])
  items.forEach((item) => {
    Object.freeze(item.review)
    Object.freeze(item)
  })
  const snapshot = structuredClone(items)

  assert.deepEqual(vocabCounts(items, NOW), { total: 2, due: 1, fresh: 1 })
  const sorted = sortVocabRows(items, NOW)
  assert.notEqual(sorted, items)
  assert.deepEqual(sorted.map((item) => item.id), ['due', 'fresh'])
  assert.deepEqual(items, snapshot)
})
