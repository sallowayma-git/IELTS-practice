#!/usr/bin/env node
/** Mascots: page states, the shared list of moods, and where a day's monster sits. */
import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { emptyMood } from '../../../apps/writing-vue/src/components/mascot/moodFor.js'
import { MOOD_NAMES } from '../../../apps/writing-vue/src/components/mascot/moods.js'
import { moodMessages } from '../../../apps/writing-vue/src/i18n/messages/mood.js'
import { moodSpot } from '../../../apps/writing-vue/src/modules/calendar/calendarCore.js'

assert.equal(emptyMood('empty'), 'calm')
assert.equal(emptyMood('no-results'), 'confused')
assert.equal(emptyMood('error'), 'hurt')
assert.equal(emptyMood('unknown'), 'calm')

// The host validates picks against its own list; a monster missing on one side could not be chosen or drawn.
const host = readFileSync(new URL('../../../crates/ielts-db/src/day_mood.rs', import.meta.url), 'utf8')
const known = host.match(/pub const MOODS[^=]*=\s*\[([^\]]*)\]/)[1].match(/[a-z]+/g)
assert.deepEqual(known, MOOD_NAMES)
for (const mood of MOOD_NAMES) assert.ok(moodMessages[`mood.${mood}`], `${mood} has a name`)

// Scattered, but the same day always lands on the same spot.
const days = Array.from({ length: 31 }, (_, index) => `2026-12-${String(index + 1).padStart(2, '0')}`)
const spots = days.map(moodSpot)
assert.deepEqual(spots, days.map(moodSpot))
const right = spots.filter((spot) => spot.right).length
assert.ok(right > 7 && right < 24, `both sides are used (${right} of 31 on the right)`)
assert.ok(new Set(spots.map((spot) => spot.style['--mood-x'])).size > 20)

console.log('mood tests passed')
