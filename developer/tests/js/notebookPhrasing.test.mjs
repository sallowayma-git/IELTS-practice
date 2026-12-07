import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { test } from 'node:test'
import {
  BANK,
  LONG_GAP_DAYS,
  RULES,
  dayNumber,
  daysBetween,
  fill,
  keyFor,
  phrase,
  pickIndex,
  placeholdersOf
} from '../../../apps/writing-vue/src/modules/notebook/phrasing.js'

const ISO = (number) => new Date(number * 86_400_000).toISOString().slice(0, 10)
const sweep = (from, count) => Array.from({ length: count }, (_, index) => ISO(dayNumber(from) + index))
const DAY = '2026-10-07'
const EMOJI = /\p{Extended_Pictographic}/u
const HEADING_TYPES = new Set(['title', 'insightTitle', 'weekTitle'])

/** Every (fact type, key, variants) triple in the bank. */
function slots() {
  return Object.entries(BANK).flatMap(([factType, keys]) =>
    Object.entries(keys).map(([key, variants]) => ({ factType, key, variants })))
}

// A fact sheet that fills every placeholder any variant can use.
const EVERYTHING = {
  up: '摘要填空', down: '段落信息配对', criterion: 'GRA', rise: 'TR', name: 'TFNG', zh: '段落信息配对',
  total: 14, correct: 11, pct: 79, basePct: 57, points: 22, assets: 2, repeat: true,
  title: 'A Brief History of Tea', wrong: 3, label: '判断题 · 对照练习', rate: 31, due: 2,
  delta: '半分', band: '6.5', prevBand: '6', count: 2, attempts: 3, minutes: 52, gap: 6,
  improved: ['判断题'], recurring: ['段落信息配对'],
  improvedNames: '判断题', recurringNames: '段落信息配对', type: '判断题'
}

/**
 * The same fields with every rule-selecting flag off, so a scenario chooses its
 * key because of its own facts and not because of a placeholder default.
 */
const NEUTRAL = {
  ...EVERYTHING,
  up: '', down: '', label: '',
  count: 0, attempts: 0, minutes: 0, written: 0, feedback: 0, reask: 0,
  quiet: false, notesOnly: false, first: false, longGap: false,
  improved: [], recurring: [], theme: '', kind: '', key: ''
}

/**
 * One scenario per (fact type, key). The first four fields are the flat sheet
 * phrasing.js reads; the scenarios are deliberately independent of compose.js
 * so a rule change shows up here as a wording change.
 */
const SCENARIOS = [
  ['title', 'quiet', { quiet: true }],
  ['title', 'noted', { notesOnly: true }],
  ['title', 'improved', { improved: ['判断题'] }],
  ['title', 'recurring', { recurring: ['段落信息配对'] }],
  ['title', 'first', { first: true }],
  ['title', 'gap', { longGap: true, gap: 6 }],
  ['title', 'several', { attempts: 2 }],
  ['title', 'single', { attempts: 1 }],
  ['title', 'writing', { written: 1 }],
  // Integration-only fallback: a coach day still needs a heading.
  ['title', 'coach', { feedback: 2 }],
  ['title', 'coach', { reask: 1 }],
  ['insightTitle', 'both', { up: '摘要填空', down: '段落信息配对' }],
  ['insightTitle', 'readingUp', { up: '摘要填空' }],
  ['insightTitle', 'readingMiss', { down: '段落信息配对' }],
  ['writingLine', 'average', { band: '6.5' }],
  ['tomorrow', 'readingDown', { key: 'readingDown' }],
  ['tomorrow', 'keep', { key: 'keep' }],
  ['planLink', 'link', { label: '判断题 · 对照练习' }],
  ['opening', 'first', { first: true }],
  ['opening', 'gap', { longGap: true, gap: 6 }],
  ['opening', 'quiet', { quiet: true }],
  ['opening', 'noted', { notesOnly: true }],
  ['attempts', 'single_timed', { attempts: 1, minutes: 30 }],
  ['attempts', 'single', { attempts: 1, minutes: 0 }],
  ['attempts', 'several_timed', { attempts: 3, minutes: 52 }],
  ['attempts', 'several', { attempts: 3, minutes: 0 }],
  ['practice', 'single', { count: 1, label: '判断题 · 对照练习' }],
  ['practice', 'several', { count: 2 }],
  ['weekTitle', 'writing', { theme: 'writing' }],
  ['weekTitle', 'reading', { theme: 'reading' }],
  ['weekTitle', 'general', { theme: 'general' }],
  ['changeLead', 'both', { improved: ['判断题'], recurring: ['段落信息配对'] }],
  ['changeLead', 'improved', { improved: ['判断题'] }],
  ['changeLead', 'recurring', { recurring: ['段落信息配对'] }],
  ...['new', 'reinforced', 'promoted', 'refined', 'improved', 'regressed', 'contradicted', 'superseded', 'other']
    .map((key) => ['note', key, { kind: key === 'new' ? 'new_candidate' : key }]),
  ...['new', 'reinforced', 'promoted', 'refined', 'improved', 'regressed', 'contradicted', 'superseded', 'other']
    .map((key) => ['noteAgain', key, { kind: key === 'new' ? 'created' : key }])
]

/** The sheet a scenario reads, with every rule flag off unless the scenario sets it. */
const sheetOf = (facts) => ({ ...NEUTRAL, ...facts })

test('every bank key has a scenario, and every scenario selects exactly its key', () => {
  const covered = new Set()
  for (const [type, key, facts] of SCENARIOS) {
    assert.equal(keyFor(type, sheetOf(facts)), key, `${type}: ${JSON.stringify(facts)} should select ${key}`)
    covered.add(`${type}.${key}`)
  }
  const declared = Object.entries(BANK).flatMap(([type, keys]) => Object.keys(keys).map((key) => `${type}.${key}`))
  assert.deepEqual([...covered].sort(), declared.sort(), 'a bank key without a scenario is untested')
  assert.deepEqual(Object.keys(RULES).sort(), Object.keys(BANK).sort(), 'every fact type has a rule and a bank')
})

test('every slot has at least six distinct plain variants: no exclamation, emoji, or 今天', () => {
  for (const { factType, key, variants } of slots()) {
    assert.ok(variants.length >= 6, `${factType}.${key} has ${variants.length} variants`)
    assert.equal(new Set(variants).size, variants.length, `${factType}.${key} repeats a variant`)
    for (const text of variants) {
      assert.ok(!text.includes('！'), `${factType}.${key}: ${text}`)
      assert.ok(!EMOJI.test(text), `${factType}.${key}: ${text}`)
      assert.ok(!text.includes('今天'), `${factType}.${key}: ${text}`)
    }
  }
})

test('headings carry no full stop; every other line is a finished sentence', () => {
  for (const { factType, key, variants } of slots()) {
    for (const text of variants) {
      assert.equal(/。$/.test(text), !HEADING_TYPES.has(factType), `${factType}.${key}: ${text}`)
      assert.ok(text.trim() === text && text.length > 0, `${factType}.${key}: blank edge in "${text}"`)
    }
  }
})

test('the day word appears only in the opening bank', () => {
  for (const { factType, variants } of slots()) {
    if (factType === 'opening') continue
    for (const text of variants) assert.ok(!text.includes('这一天'), `${factType}: ${text}`)
  }
})

test('texts are unique across the keys of one fact type, and across note and noteAgain', () => {
  for (const factType of Object.keys(BANK)) {
    if (factType === 'note' || factType === 'noteAgain') continue
    const all = Object.values(BANK[factType]).flat()
    assert.equal(new Set(all).size, all.length, `${factType} repeats a sentence across keys`)
  }
  const notes = [...Object.values(BANK.note).flat(), ...Object.values(BANK.noteAgain).flat()]
  assert.equal(new Set(notes).size, notes.length)
})

test('every placeholder is filled from a full fact sheet, and nothing is left dangling', () => {
  for (const { factType, key, variants } of slots()) {
    for (const template of variants) {
      for (const name of placeholdersOf(template)) {
        assert.ok(name in EVERYTHING, `${factType}.${key} uses unknown {${name}}`)
      }
      const text = fill(template, EVERYTHING)
      assert.ok(text && !/[{}]|undefined|NaN|null/.test(text), `${factType}.${key}: ${template}`)
      assert.ok(!/[，；：、]。|。。/.test(text), `${factType}.${key}: dangling punctuation in "${text}"`)
    }
  }
})

test('a missing fact omits its sentence: no holes, no stray punctuation', () => {
  assert.equal(phrase('writingLine', { band: '', count: 1 }, DAY), '')
  assert.equal(fill('{a} 天', {}), '')
  assert.equal(fill('{a} 天', { a: '' }), '')
  assert.equal(fill('{a} 天', { a: Number.NaN }), '')
  assert.equal(fill('{a} 天', { a: 0 }), '0 天')
})

test('the same date reads the same; a full sweep of days uses every variant of a key', () => {
  for (const { factType, key, variants } of slots()) {
    const facts = sheetOf(sampleFor(factType, key))
    const first = phrase(factType, facts, DAY)
    const again = phrase(factType, facts, DAY)
    assert.equal(first, again)
    const seen = new Set(sweep(DAY, variants.length * 2).map((day) => pickIndex(`${factType}.${key}`, variants.length, day)))
    assert.equal(seen.size, variants.length, `${factType}.${key} does not use every variant`)
  }
})

test('consecutive days never repeat a variant, across months, years and bank sizes', () => {
  for (const size of [6, 7, 8]) {
    for (const start of ['2026-01-25', '2026-10-27', '2027-12-29']) {
      const picks = sweep(start, 400).map((day) => pickIndex(`probe.${size}`, size, day))
      for (let index = 1; index < picks.length; index += 1) {
        assert.notEqual(picks[index], picks[index - 1], `repeat at ${start}+${index} for size ${size}`)
      }
    }
  }
})

test('pick indices are stable, in range, and independent per fact type', () => {
  for (const day of sweep('2026-09-01', 60)) {
    const index = pickIndex('insightTitle.readingUp', 6, day)
    assert.ok(index >= 0 && index < 6)
  }
  const moving = sweep('2026-09-01', 30).filter((day) => pickIndex('insightTitle.readingUp', 6, day) !== pickIndex('writingLine.average', 6, day))
  assert.ok(moving.length > 0, 'types move in lockstep')
})

test('rule: insightTitle picks the headline the day earns, in priority order', () => {
  assert.equal(keyFor('insightTitle', { up: '判断题', down: '段落信息配对' }), 'both')
  assert.equal(keyFor('insightTitle', { up: '判断题' }), 'readingUp')
  assert.equal(keyFor('insightTitle', { down: '段落信息配对' }), 'readingMiss')
  assert.equal(keyFor('insightTitle', {}), null)
})

test('numbers: whole counts and half bands; never decimals or a plus sign', () => {
  for (const { factType, variants } of slots()) {
    for (const template of variants) {
      const text = fill(template, EVERYTHING)
      if (!text) continue
      assert.ok(!/\d\.\d/.test(text.replace(/Band \d\.\d/g, '')), `${factType}: ${text}`)
      assert.ok(!/[+＋]\s?\d+%/.test(text), `${factType}: ${text}`)
    }
  }
})

test('rule: the writing line states the average band, or says nothing without one', () => {
  assert.equal(keyFor('writingLine', { band: '6.5', count: 1 }), 'average')
  assert.equal(keyFor('writingLine', { band: '' }), null)
})

test('rule: tomorrow sentence follows the one signal that chose its facts', () => {
  assert.equal(keyFor('tomorrow', { key: 'readingDown' }), 'readingDown')
  assert.equal(keyFor('tomorrow', {}), null)
  assert.ok(phrase('tomorrow', { key: 'keep' }, DAY).startsWith('明天只做一件事'))
})

test('the title and opening rules pick their keys, coach heading included', () => {
  assert.equal(keyFor('title', { quiet: true }), 'quiet')
  assert.equal(keyFor('title', { notesOnly: true }), 'noted')
  assert.equal(keyFor('title', { first: true }), 'first')
  assert.equal(keyFor('title', { feedback: 2 }), 'coach')
  assert.equal(keyFor('title', { reask: 1 }), 'coach')
  assert.equal(keyFor('title', {}), null)
  assert.equal(keyFor('opening', { first: true }), 'first')
  assert.equal(keyFor('opening', { longGap: true, gap: 6 }), 'gap')
  assert.equal(keyFor('opening', { quiet: false, notesOnly: false, first: false, longGap: false }), null)
  assert.equal(keyFor('attempts', { attempts: 1, minutes: 0 }), 'single')
  assert.equal(keyFor('practice', { count: 1 }), 'single')
})

test('the gap rule and the day helpers', () => {
  assert.equal(LONG_GAP_DAYS, 5)
  assert.equal(daysBetween('2026-10-01', '2026-10-07'), 6)
  assert.ok(Number.isNaN(daysBetween('garbage', '2026-10-07')))
  assert.equal(pickIndex('x', 1, DAY), 0)
  assert.equal(RULES.weekTitle({ theme: 'writing' }), 'writing')
  assert.equal(RULES.weekTitle({}), null)
})

test('the source has no model call, no network, no host call', () => {
  const source = readFileSync(new URL('../../../apps/writing-vue/src/modules/notebook/phrasing.js', import.meta.url), 'utf8')
  for (const forbidden of ['fetch(', 'invoke', 'import(', 'XMLHttpRequest', 'api/']) {
    assert.ok(!source.includes(forbidden), `phrasing.js mentions ${forbidden}`)
  }
})

/** Facts that make a given key the one that is chosen (used by the stability test). */
function sampleFor(factType, key) {
  return SCENARIOS.find(([type, named]) => type === factType && named === key)?.[2] ?? {}
}
