import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { test } from 'node:test'

const base = '../../../apps/writing-vue/src/modules/vocabulary/dictation/'
const { choiceAnswerText, spellingMatches } = await import(`${base}spellingMatch.js`)
const { letterDiff } = await import(`${base}letterDiff.js`)
const { exampleSegments, maskMeaning } = await import(`${base}meaningMask.js`)
const { buildChoices, firstSense } = await import(`${base}choiceOptions.js`)
const { MODES, resolveMode } = await import(`${base}dictationModes.js`)
const queue = await import(`${base}dictationQueue.js`)
const { buildAnswerCommand, flushOutbox, MAX_REJECTIONS } = await import(`${base}answerOutbox.js`)
const { effectiveWalkman, meaningSpeech, repetitionClips } = await import(`${base}walkmanText.js`)
const { createKeyRouter } = await import(`${base}practiceKeys.js`)

const fixture = JSON.parse(readFileSync(new URL('../fixtures/spelling_match_cases.json', import.meta.url), 'utf8'))

test('spelling matcher agrees with the shared fixture', () => {
  for (const { expected, input, correct } of fixture) {
    assert.equal(spellingMatches(expected, input), correct, JSON.stringify({ expected, input }))
  }
})

test('letter diff marks wrong, missing and extra letters', () => {
  const kinds = diff => diff.map(part => part.kind).join(',')
  assert.equal(kinds(letterDiff('cat', 'cat')), 'ok,ok,ok')
  assert.equal(kinds(letterDiff('cat', 'cut')), 'ok,wrong,ok')
  assert.equal(kinds(letterDiff('cat', 'ct')), 'ok,missing,ok')
  assert.equal(kinds(letterDiff('cat', 'cart')), 'ok,ok,extra,ok')
  const phrase = letterDiff('ice cream', 'ice crem')
  assert.equal(phrase.filter(part => part.kind !== 'ok').length, 1)
  assert.equal(phrase.map(part => part.char).join(''), 'ice cream')
})

test('meaning mask hides English but keeps part-of-speech tags', () => {
  assert.equal(maskMeaning('n. 放弃；abandon oneself'), 'n. 放弃；***')
  assert.equal(maskMeaning('adj. 很大的 (very big)'), 'adj. 很大的 (***)')
})

test('example sentence blanks the target and simple inflections until revealed', () => {
  const hidden = exampleSegments('He abandoned the plan; abandon it.', 'abandon', false)
  assert.equal(hidden.map(part => part.text).join(''), 'He ___ the plan; ___ it.')
  const shown = exampleSegments('He abandoned the plan.', 'abandon', true)
  assert.deepEqual(shown.filter(part => part.hit).map(part => part.text), ['abandoned'])
  assert.equal(exampleSegments('Plain.', '', false).map(part => part.text).join(''), 'Plain.')
})

const word = (id, term, definition) => ({ id, term, definition, tags: [] })
const pool = [
  word('a', 'alpha', 'n. 开始（初始）；起点'), word('b', 'beta', 'n. 第二；次要'), word('c', 'gamma', 'v. 跑'),
  word('d', 'delta', 'n. 三角洲'), word('e', 'eps', 'adj. 小的')
]

test('choice options: one correct, same POS preferred, no repeated order', () => {
  assert.equal(firstSense('n. 开始（初始）；起点'), '开始')
  const options = buildChoices(pool[0], pool, { random: Math.random })
  assert.equal(options.length, 4)
  assert.equal(options.filter(option => option.correct).length, 1)
  assert.ok(!options.some(option => option.itemId === 'c' || option.itemId === 'e') || options.length === 4)
  const nouns = buildChoices(pool[0], pool).map(option => option.itemId).sort()
  assert.deepEqual(nouns.filter(id => ['a', 'b', 'd'].includes(id)), ['a', 'b', 'd'])
  const first = buildChoices(pool[0], pool).map(option => option.itemId)
  for (let n = 0; n < 20; n++) {
    assert.notDeepEqual(buildChoices(pool[0], pool, { previous: first }).map(option => option.itemId), first)
  }
})

test('mode table: smart resolves per source and choice modes need a meaning', () => {
  assert.equal(resolveMode('smart', { tags: ['reading'], definition: 'x' }, { kind: 'lists', listIds: [] }), 'word_choice')
  assert.equal(resolveMode('smart', { tags: ['listening'], definition: 'x' }, { kind: 'lists', listIds: [] }), 'listen_choice')
  assert.equal(resolveMode('smart', { tags: ['reading'], definition: 'x' }, { kind: 'dictationMistakes', listIds: [] }), 'dictation')
  assert.equal(resolveMode('smart', { tags: [], definition: 'x' }, { kind: 'lists', listIds: ['reading-highlights'] }), 'word_choice')
  assert.equal(resolveMode('word_choice', { definition: '' }, null), 'dictation')
  assert.equal(MODES.recall.audioOnLoad, false)
})

function round(ids, loop = true) {
  return queue.createRound({ sessionId: 's', poolLabel: 'p', pool: { kind: 'lists', listIds: [] }, itemIds: ids, loop })
}

test('wrong word loop re-queues two copies and needs both answered right', () => {
  let r = round(['a', 'b', 'c', 'd', 'e', 'f', 'g', 'h', 'i', 'j', 'k', 'l'])
  r = queue.answer(r, false, 'x')
  const copies = r.queue.map((entry, i) => [i, entry]).filter(([, entry]) => entry.itemId === 'a' && entry.copy > 0).map(([i]) => i)
  assert.deepEqual(copies, [4, 10])
  assert.equal(r.streak, 0)
  r = queue.answer(r, true)
  assert.equal(queue.progress(r).cleared, 1)
  r = queue.answer(queue.answer(queue.answer(r, true), true), true)
  r = queue.answer(r, true)
  assert.ok(!r.cleared.has('a'))
  while (r.queue[r.index]?.itemId !== 'a') r = queue.answer(r, true)
  r = queue.answer(r, false)
  assert.equal(r.queue.slice(r.index).filter(entry => entry.itemId === 'a').length, 2)
})

test('short queues append copies; a skipped word counts as wrong', () => {
  let r = round(['a', 'b'])
  r = queue.answer(r, null)
  assert.deepEqual(r.queue.map(entry => entry.itemId), ['a', 'b', 'a', 'a'])
  assert.equal(queue.summarize(r).wrong[0].skipped, true)
})

test('without the loop a wrong answer still finishes the word', () => {
  const r = queue.answer(round(['a'], false), false, 'z')
  assert.ok(queue.isFinished(r))
  assert.equal(queue.progress(r).cleared, 1)
})

test('markKnown keeps the current word in the deduplicated Walkman queue', () => {
  const r = queue.setWalkIndex(round(['a', 'a', 'b', 'c']), 2)
  const withoutEarlierWord = queue.markKnown(r, 'a')
  assert.equal(withoutEarlierWord.walkIndex, 1)
  assert.equal(queue.distinctIds(withoutEarlierWord)[withoutEarlierWord.walkIndex], 'c')

  const withoutCurrentWord = queue.markKnown(withoutEarlierWord, 'c')
  assert.equal(withoutCurrentWord.walkIndex, 0)
  assert.equal(queue.distinctIds(withoutCurrentWord)[withoutCurrentWord.walkIndex], 'b')
  assert.equal(queue.markKnown(withoutCurrentWord, 'b').walkIndex, 0)

  const playingMiddle = queue.setWalkIndex(round(['a', 'b', 'c']), 1)
  const withoutMiddle = queue.markKnown(playingMiddle, 'b')
  assert.equal(queue.distinctIds(withoutMiddle)[withoutMiddle.walkIndex], 'c')
})

test('markKnown removes every copy, previous steps back, streak and summary', () => {
  let r = round(['a', 'b', 'c'])
  r = queue.answer(r, true)
  r = queue.answer(r, true)
  assert.equal(r.streak, 2)
  r = queue.previous(r)
  assert.equal(r.index, 1)
  r = queue.markKnown(r, 'a')
  assert.deepEqual(r.queue.map(entry => entry.itemId), ['b', 'c'])
  assert.equal(r.index, 0)
  r = queue.answer(queue.answer(r, true), false)
  const summary = queue.summarize(r)
  assert.equal(summary.total, 2)
  assert.equal(summary.correct, 1)
})

test('batch selection filters known words and shuffles within a batch only', () => {
  const items = ['a', 'b', 'c', 'd', 'e'].map(id => ({ id }))
  const picked = queue.selectBatch(items, { knownIds: ['b'], batchSize: 2, shuffle: false })
  assert.deepEqual(picked.itemIds, ['a', 'c'])
  assert.deepEqual(picked.restIds, ['d', 'e'])
  assert.equal(picked.poolSize, 4)
  const shuffled = queue.selectBatch(items, { batchSize: 3, shuffle: true, random: () => 0 })
  assert.deepEqual([...shuffled.itemIds].sort(), ['a', 'b', 'c'])
})

test('snapshot round trip drops unknown words and keeps the outbox', () => {
  let r = round(['a', 'b', 'c'])
  r = queue.answer(r, true)
  const command = buildAnswerCommand({ round: r, itemId: 'a', practiceMode: 'dictation', correct: true, typed: 'a', requestId: 'r1', answeredAt: 'now' })
  r = queue.queueAnswer(r, command)
  const saved = JSON.parse(JSON.stringify(queue.serializeRound(r)))
  const restored = queue.restoreRound(saved, ['a', 'c'])
  assert.deepEqual(restored.queue.map(entry => entry.itemId), ['a', 'c'])
  assert.equal(restored.index, 1)
  assert.equal(restored.outbox.length, 1)
  assert.equal(queue.restoreRound({ ...saved, version: 1 }, ['a']), null)
})

test('answer commands: choice terms, skips and list ids', () => {
  const r = { sessionId: 's', listId: 'l1' }
  const typed = buildAnswerCommand({ round: r, itemId: 'a', practiceMode: 'dictation', correct: false, typed: ' hello ', requestId: 'r', answeredAt: 't' })
  assert.deepEqual(typed, { requestId: 'r', itemId: 'a', sessionId: 's', practiceMode: 'dictation', skipped: false, answeredAt: 't', listId: 'l1', spellingAnswer: 'hello' })
  const skipped = buildAnswerCommand({ round: { sessionId: 's', listId: null }, itemId: 'a', practiceMode: 'word_choice', correct: null, requestId: 'r', answeredAt: 't' })
  assert.equal(skipped.skipped, true)
  assert.ok(!('listId' in skipped) && !('spellingAnswer' in skipped))
})

test('outbox keeps failed answers queued and drops unsendable ones', async () => {
  const commands = [{ requestId: '1' }, { requestId: '2' }, { requestId: '3' }]
  const acked = []
  const read = () => commands.find(command => !acked.includes(command.requestId))
  const ack = id => acked.push(id)
  const send = async (command) => {
    if (command.requestId === '1') throw Object.assign(new Error('gone'), { code: 'vocab.dictation_item_missing' })
    if (command.requestId === '3') throw new Error('offline')
  }
  const { failure } = await flushOutbox({ read, ack, send })
  assert.deepEqual(acked, ['1', '2'])
  assert.equal(failure.message, 'offline')
})

test('walkman clips follow the spec', () => {
  const item = { term: 'a-b', definition: 'n. 第一个；开头 (x)' }
  const all = { speakWord: true, speakMeaning: true, spellLetters: true }
  assert.deepEqual(repetitionClips(item, all).map(clip => `${clip.kind}:${clip.text}`),
    ['word:a-b', 'letter:A', 'letter:B', 'word:a-b', 'meaning:第一个'])
  assert.equal(meaningSpeech('adj. 好（的）；棒'), '好')
  assert.equal(effectiveWalkman({ speakWord: false, speakMeaning: false }).speakWord, true)
  assert.deepEqual(repetitionClips(item, { speakWord: false, speakMeaning: true, spellLetters: true }).map(clip => clip.kind), ['meaning'])
})

test('a tapped Shift fires, a Shift used for capitals does not', () => {
  const router = createKeyRouter({ getShortcuts: () => ({}), getGroup: () => 'dictation', inputIsEmpty: () => true })
  const target = { tagName: 'INPUT', type: 'text', getAttribute: () => null }
  const key = (name, extra = {}) => ({ key: name, target, ...extra })
  assert.equal(router.onKeyDown(key('Shift', { shiftKey: true })), null)
  assert.equal(router.onKeyUp(key('Shift')), 'skipWrong')
  router.onKeyDown(key('Shift', { shiftKey: true }))
  router.onKeyDown(key('A', { shiftKey: true }))
  assert.equal(router.onKeyUp(key('Shift')), null)
})

test('choice answers on slash terms send the first accepted variant', () => {
  assert.equal(choiceAnswerText('colour/color'), 'colour')
  assert.equal(choiceAnswerText('abandon'), 'abandon')
  assert.ok(spellingMatches('colour/color', choiceAnswerText('colour/color')))
})

test('next batches come from the frozen rest list without losing words', () => {
  const items = ['a', 'b', 'c', 'd', 'e', 'f', 'g'].map(id => ({ id }))
  const first = queue.selectBatch(items, { batchSize: 3, shuffle: true, random: () => 0.5 })
  const r = queue.createRound({ sessionId: 's', poolLabel: 'p', pool: { kind: 'lists', listIds: [] }, itemIds: first.itemIds, restIds: first.restIds })
  assert.ok(queue.hasNextBatch(r))
  const seen = [...first.itemIds]
  let rest = first.restIds
  while (rest.length) {
    const next = queue.selectBatch(rest.map(id => ({ id })), { batchSize: 3, shuffle: true, random: () => 0.1, knownIds: ['d'] })
    seen.push(...next.itemIds)
    rest = next.restIds
  }
  assert.deepEqual([...seen].sort(), ['a', 'b', 'c', 'e', 'f', 'g'].concat(first.itemIds.includes('d') ? ['d'] : []).sort())
  assert.ok(!queue.hasNextBatch({ ...r, restIds: [] }))
})

test('inflection masking: doubled consonants, phrases, no stray -d', () => {
  const hide = (text, term) => exampleSegments(text, term, false).map(part => part.text).join('')
  assert.equal(hide('She stopped and was stopping.', 'stop'), 'She ___ and was ___.')
  assert.equal(hide('The wagond is odd.', 'wagon'), 'The wagond is odd.')
  assert.equal(hide('He likes it and liked it.', 'like'), 'He ___ it and ___ it.')
  assert.equal(hide('She takes off her coat.', 'take off'), 'She ___ her coat.')
  assert.equal(hide('A well-being plan and well being.', 'well-being'), 'A ___ plan and ___.')
  assert.equal(hide('Ünited states', 'ited'), 'Ünited states')
})

test('the previous-word card never shows the word now on screen', () => {
  let r = round(['a', 'b', 'c'])
  r = queue.answer(r, true, 'a')
  r = queue.answer(r, true, 'b')
  assert.equal(queue.previousAnswer(r).itemId, 'b')
  r = queue.previous(r)
  assert.equal(queue.previousAnswer(r).itemId, 'a')
  r = queue.previous(r)
  assert.equal(queue.previousAnswer(r), null)
  const held = queue.answer(round(['x', 'y']), false, 'z')
  assert.equal(queue.previousAnswer(held, 2), null)
  assert.equal(queue.previousAnswer(held, 1).itemId, 'x')
})

test('a command rejected five times is dead-lettered instead of blocking the queue', async () => {
  const commands = [{ requestId: '1' }, { requestId: '2' }]
  const acked = []
  const dead = []
  const failures = new Map()
  const read = () => commands.find(command => !acked.includes(command.requestId) && !dead.includes(command.requestId))
  const send = async (command) => {
    if (command.requestId === '1') throw Object.assign(new Error('bad'), { code: 'vocab.something' })
  }
  const options = { read, ack: id => acked.push(id), send, deadLetter: id => dead.push(id), failures }
  for (let n = 1; n < MAX_REJECTIONS; n++) {
    const { failure } = await flushOutbox(options)
    assert.ok(failure, `attempt ${n} keeps the command queued`)
  }
  const done = await flushOutbox(options)
  assert.equal(done.failure, null)
  assert.deepEqual(dead, ['1'])
  assert.deepEqual(acked, ['2'])
  const transport = [{ requestId: 't' }]
  const result = await flushOutbox({ read: () => transport[0], ack() {}, send: async () => { throw new Error('offline') }, deadLetter: () => assert.fail('transport errors never dead-letter'), failures: new Map() })
  assert.equal(result.failure.message, 'offline')
})

test('recall without a meaning falls back to dictation', () => {
  assert.equal(resolveMode('recall', { definition: '  ' }, null), 'dictation')
  assert.equal(resolveMode('recall', { definition: 'n. 词' }, null), 'recall')
})

test('whitespace-only definitions never become distractors; "vt. & vi." prefixes are stripped', () => {
  assert.equal(firstSense('vt. & vi. 放弃'), '放弃')
  const blank = [word('a', 'alpha', 'n. 开始'), word('b', 'beta', '   '), word('c', 'gamma', 'n. 第二'), word('d', 'delta', 'n. 三'), word('e', 'eps', 'n. 四')]
  assert.ok(!buildChoices(blank[0], blank).some(option => option.itemId === 'b'))
})
