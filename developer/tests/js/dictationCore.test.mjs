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
const { buildAnswerCommand, flushOutbox, retryDelay } = await import(`${base}answerOutbox.js`)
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

test('both choice modes preserve the selected ID even when the spelling matcher accepts the distractor', () => {
  const target = word('phrase', 'every day', '每天')
  const distractor = word('adjective', 'everyday', '日常的')
  const options = buildChoices(target, [target, distractor], { random: () => 0 })
  const wrong = options.find(option => !option.correct)
  assert.ok(spellingMatches(target.term, wrong.term))
  for (const practiceMode of ['word_choice', 'listen_choice']) {
    const r = round([target.id], false)
    const base = { round: r, itemId: target.id, practiceMode, requestId: 'r', answeredAt: 'now' }
    const command = buildAnswerCommand({ ...base, selectedItemId: wrong.itemId, typed: wrong.term, correct: wrong.correct })
    assert.equal(command.selectedItemId, distractor.id)
    assert.equal(command.itemId, target.id)
    assert.equal(command.spellingAnswer, 'everyday')
    assert.equal(command.skipped, false)
    const saved = queue.roundSnapshot(queue.queueAnswer(r, command))
    assert.deepEqual(queue.restoreRound(saved, [target.id]).outbox, [command])
    assert.ok(!('selectedItemId' in buildAnswerCommand({ ...base, correct: null, selectedItemId: wrong.itemId })))
  }
})

test('outbox separates explicit input rejections, successful saves and transport errors', async () => {
  const commands = [queuedAnswer('1', 'a'), queuedAnswer('2', 'b'), queuedAnswer('3', 'c')]
  const acked = []
  const rejected = []
  const read = eligible => commands.find(command => eligible(command) && !acked.includes(command.requestId) && !rejected.includes(command.requestId))
  const ack = id => acked.push(id)
  const send = async (command) => {
    if (command.requestId === '1') throw Object.assign(new Error('gone'), { code: 'vocab.dictation_item_missing' })
    if (command.requestId === '3') throw new Error('offline')
  }
  const { failure } = await flushOutbox({ read, ack, send, deadLetter: id => rejected.push(id) })
  assert.deepEqual(acked, ['2'])
  assert.deepEqual(rejected, ['1'])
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

test('two missed-word rounds and restarts preserve all 31 or 61 original words, in batches of 30', () => {
  for (const count of [31, 61]) {
    const ids = Array.from({ length: count }, (_, i) => String(i + 1))
    const batch = rest => queue.selectBatch(rest.map(id => ({ id })), { batchSize: 30, shuffle: false })
    const launch = selection => queue.createRound({ ...selection, sessionId: 's', poolLabel: 'original', loop: false })
    const reload = current => queue.restoreRound(JSON.parse(JSON.stringify(queue.roundSnapshot(current))), ids)
    let r = launch(batch(ids))
    const seen = queue.distinctIds(r)
    r = queue.answer(r, false)
    while (!queue.isFinished(r)) r = queue.answer(r, true)
    for (let retry = 0; retry < 2; retry++) {
      r = reload(launch(queue.missedBatch(r, new Set())))
      assert.ok(r.retry)
      assert.deepEqual(queue.distinctIds(r), ['1'])
      assert.deepEqual(r.restIds, ids.slice(30))
      r = reload(queue.answer(r, retry === 1))
    }
    while (queue.hasNextBatch(r)) {
      r = launch(batch(r.restIds))
      assert.ok(!r.retry)
      seen.push(...queue.distinctIds(r))
      while (!queue.isFinished(r)) r = queue.answer(r, true)
      if (queue.hasNextBatch(r)) r = reload(r)
    }
    assert.deepEqual(seen, ids)
    assert.equal(queue.roundSnapshot(r), null)
  }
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

function queuedAnswer(requestId, itemId = 'last') {
  return buildAnswerCommand({
    round: { sessionId: 's' }, itemId, requestId, answeredAt: '2026-12-19T12:00:00Z',
    practiceMode: 'dictation', correct: false, typed: 'wrong'
  })
}

test('five coded write failures retain the last answer through backoff and restart', async () => {
  const command = queuedAnswer('stable-id')
  let r = queue.answer(queue.queueAnswer(round(['last'], false), command), false, 'wrong')
  let time = 0
  const sent = []
  const retries = new Map()
  const options = {
    read: eligible => r.outbox.find(eligible), now: () => time, retries,
    ack: id => { r = queue.ackAnswer(r, id) },
    deadLetter: () => assert.fail('transient errors are retried'),
    send: async cmd => {
      sent.push(cmd)
      if (sent.length <= 5) throw Object.assign(new Error('database busy'), { code: 'enrichment.error', retryable: false })
    }
  }
  for (const delay of [5000, 10000, 20000, 40000, 60000]) {
    assert.ok((await flushOutbox(options)).failure)
    assert.equal(retryDelay(retries, time), delay)
    const attempts = sent.length
    await flushOutbox(options)
    assert.equal(sent.length, attempts)
    time += delay
  }
  const snapshot = JSON.parse(JSON.stringify(queue.roundSnapshot(r)))
  assert.deepEqual(snapshot.outbox, [command])
  r = queue.restoreRound(snapshot, ['last'])
  retries.clear()
  await flushOutbox(options)
  await flushOutbox(options)
  assert.deepEqual(sent, Array(6).fill(command))
  assert.equal(queue.roundSnapshot(r), null)
})

test('a delayed miss holds only the same word, and manual retry retains request order', async () => {
  let r = { ...round(['a', 'b']), outbox: [queuedAnswer('1', 'a'), queuedAnswer('2', 'a'), queuedAnswer('3', 'b')] }
  const sent = []
  const retries = new Map()
  const flush = () => flushOutbox({
    read: eligible => r.outbox.find(eligible), retries, now: () => 0,
    ack: id => { r = queue.ackAnswer(r, id) },
    send: async cmd => {
      sent.push(cmd.requestId)
      if (sent.length === 1) throw Object.assign(new Error('lost reply'), { code: 'tauri.unknown' })
    }
  })
  await flush()
  assert.deepEqual(sent, ['1', '3'])
  retries.clear()
  await flush()
  assert.deepEqual(sent, ['1', '3', '1', '2'])
  assert.deepEqual(r.outbox, [])
})

test('rejected commands survive an otherwise empty snapshot and old failed commands retry exactly once', async () => {
  const command = queuedAnswer('failed')
  let r = queue.queueAnswer(round(['last']), command)
  r = queue.markKnown(r, 'last')
  await flushOutbox({
    read: eligible => r.outbox.find(eligible),
    ack: () => assert.fail('a rejected command has no receipt'),
    deadLetter: (id, code) => { r = queue.failAnswer(r, id, code) },
    send: async () => { throw Object.assign(new Error('invalid'), { code: 'vocab.dictation_invalid_answer' }) }
  })
  const saved = JSON.parse(JSON.stringify(queue.roundSnapshot(r)))
  const restored = queue.restoreRound(saved, [])
  assert.deepEqual(restored.outbox, [])
  assert.equal(restored.failed.length, 1)
  assert.deepEqual(queue.retryFailed(restored).outbox, [command])
  const legacy = queue.restoreRound({ ...saved, failed: [command, command] }, [])
  assert.deepEqual(legacy.outbox, [command])
  assert.deepEqual(legacy.failed, [])
})

test('a late receipt cannot overwrite a newer panel snapshot after unmount', async () => {
  let alive = true
  await flushOutbox({
    read: () => queuedAnswer('late'), alive: () => alive,
    send: async () => { alive = false },
    ack: () => assert.fail('the next mounted panel owns the snapshot')
  })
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
