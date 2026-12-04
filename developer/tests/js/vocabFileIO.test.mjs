import assert from 'node:assert/strict'
import { test } from 'node:test'
import { buildShareableWordList, buildVocabularyProgress, indexCoreVocabulary, orderCoreVocabulary, parseVocabularyFile, parseVocabularyImport, parseVocabularyProgress, projectLegacyReadingPhonetic, stageVocabularyImport } from '../../../apps/writing-vue/src/modules/vocabulary/vocabFileIO.js'
import { DEFAULT_VOCAB_STUDY_PLAN, mergeVocabStudyPlanEdits, vocabStudyPlanForList } from '../../../apps/writing-vue/src/modules/vocabulary/vocabStudyPlan.js'

test('wordlist import stages additions separately from changes to the selected list', () => {
  const coreApple = { id: 'apple', term: 'apple', normalizedTerm: 'apple', definition: 'core meaning', review: { correctCount: 3 } }
  const bookBanana = { id: 'banana', term: 'banana', normalizedTerm: 'banana', definition: 'book meaning' }
  const customApple = { ...coreApple, definition: 'custom meaning', example: 'preserved example' }
  const entries = parseVocabularyFile('share.json', JSON.stringify({ type: 'wordlist', entries: [
    { word: 'Apple', meaning: 'new meaning', freq: 2 },
    { word: 'apple', phonetic: '/æpəl/' },
    { word: 'banana', meaning: 'current list meaning' },
    { word: 'pear', meaning: 'new word' }
  ] }))
  const [apple, banana, pear] = stageVocabularyImport(entries, [coreApple, bookBanana], [customApple])
  assert.deepEqual(apple, { term: 'Apple', item: coreApple, patch: { definition: 'new meaning', phonetic: 'æpəl', freq: 1 }, status: 'updated' })
  assert.deepEqual(banana, { term: 'banana', item: bookBanana, patch: { definition: 'current list meaning' }, status: 'added' })
  assert.deepEqual(pear, { term: 'pear', item: undefined, patch: { definition: 'new word' }, status: 'added' })
  assert.equal(coreApple.definition, 'core meaning')
  assert.equal(customApple.example, 'preserved example')
})

test('legacy backup keeps independent lists, original ordering and schedule metadata', () => {
  const word = { word: 'apple', meaning: '苹果', box: 4, phonetic: '/ˈæpəl/', correctCount: 3,
    lastReviewed: '2026-09-08T01:00:00Z', nextReview: 'invalid', reviewHistory: [{ grade: 3 }] }
  const progress = parseVocabularyProgress(JSON.stringify({ envelopes: {
    'vocab.words': { data: [word, { word: 'pear', meaning: '梨' }] },
    'vocab.lists': { data: { 'spelling-errors': { name: '拼错的词', words: [{ ...word, correctCount: 6 }] } } },
    'vocab.userConfig': { data: { activeListId: 'spelling-errors', dailyNew: 8 } }
  } }))
  assert.equal(progress.lists[1].listId, progress.activeListId)
  assert.deepEqual(progress.lists[0].words.map(entry => entry.word), ['apple', 'pear'])
  assert.equal(progress.lists[0].words[0].phonetic, 'ˈæpəl')
  assert.equal(progress.lists[0].words[0].nextReview, null)
  assert.equal(progress.lists[1].words[0].correctCount, 6)
  const exported = buildVocabularyProgress({ listId: 'default', items: [{ id: 'w', term: 'apple', definition: '苹果',
    review: { initialized: true, ease: 2.3, box: 4 } }], metadata: { w: { reviewHistory: word.reviewHistory } } })
  assert.equal(exported.words[0].box, 4)
  assert.equal(exported.words[0].easeFactor, 2.3)
  assert.deepEqual(exported.words[0].reviewHistory, [{ grade: 3 }])
})

test('shareable wordlists round-trip scoped content and omit review progress and notes', () => {
  const word = { term: 'arc', normalizedTerm: 'arc', definition: '曲线', phonetic: '/ɑːk/', freq: 0, example: 'An arc.', review: { correctCount: 1 }, note: 'private' }
  const exported = buildShareableWordList([word], 'custom', '我的词表')
  assert.equal(exported.type, 'wordlist')
  assert.equal(exported.name, '我的词表')
  assert.equal(exported.category, 'external')
  assert.deepEqual(exported.entries, [{ word: 'arc', meaning: '曲线', example: 'An arc.', phonetic: 'ɑːk', freq: 0 }])
  const [row] = stageVocabularyImport(parseVocabularyFile('share.json', JSON.stringify(exported)), [word], [{ ...word, phonetic: 'ɑːk' }])
  assert.equal(row.status, 'unchanged')
})

test('the built-in list keeps original frequencies regardless of canonical IDs or later additions', () => {
  const index = indexCoreVocabulary([{ word: 'emperor', freq: 1 }, { word: 'exact', freq: 0.9997 }, { word: 'Emperor', freq: 0 }])
  const items = [{ id: 'c', term: 'extra', definition: '额外' }, { id: 'b', term: 'exact', definition: '精确', freq: 0 }, { id: 'my-old-id', term: 'Emperor', definition: '皇帝' }]
  const ordered = orderCoreVocabulary(items, index)
  const { entries } = buildShareableWordList(ordered, 'default', 'IELTS 核心词表')
  assert.deepEqual(entries.map(entry => [entry.word, entry.freq]), [['Emperor', 1], ['exact', 0], ['extra', undefined]])
  assert.equal(items[2].freq, undefined)
})

test('external backup wrappers work in vocabulary progress restore as well as reading restore', () => {
  const data = { format: 'ielts-atlas-data-v2', envelopes: { 'vocab.words': { data: [{ word: 'pear', meaning: '梨' }] } } }
  assert.deepEqual(parseVocabularyProgress(JSON.stringify({ data })), parseVocabularyProgress(JSON.stringify(data)))
  assert.equal(parseVocabularyProgress(JSON.stringify(data)).updateExisting, true)
  data.envelopes['vocab.readingState'] = { state: 'present', data: {} }
  assert.equal(parseVocabularyProgress(JSON.stringify(data)).updateExisting, false)
})

test('full legacy restore preserves three old shortcut keys and assigns a free fourth one', () => {
  const progress = parseVocabularyProgress(JSON.stringify({ envelopes: {
    'vocab.words': { data: [{ word: 'pear', meaning: '梨' }] },
    'preferences.values': { data: { vocabShortcuts: { easy: '4', good: '2', hard: '3' } } }
  } }))
  assert.deepEqual(progress.lists[0].config.shortcuts, { easy: '4', good: '2', hard: '3', wrong: '0' })
})

test('old reading notes supply IPA only when the reading word has no explicit phonetics', () => {
  const item = { term: 'carves' }
  const note = '音标: kɑ:vz;kævz；来源：文章'
  assert.deepEqual(projectLegacyReadingPhonetic(item, 'reading-highlights', note), { ...item, phonetic: 'kɑ:vz;kævz' })
  assert.equal(projectLegacyReadingPhonetic(item, 'default', note), item)
  const explicit = { ...item, phonetic: 'kɑːvz' }
  assert.equal(projectLegacyReadingPhonetic(explicit, 'reading-highlights', note), explicit)
  assert.equal(item.phonetic, undefined)
})

test('study plan edits retain newer imported settings and list-specific extensions', () => {
  const baseline = DEFAULT_VOCAB_STUDY_PLAN
  const saved = { ...baseline, newLimit: 9, theme: 'dark', listPlans: { custom: { newLimit: 8 } } }
  const next = mergeVocabStudyPlanEdits(saved, baseline, { ...baseline, reviewLimit: 40 })
  assert.deepEqual(next, { ...saved, reviewLimit: 40 })
})

test('list study and exported progress honor valid overrides and inherit the rest', () => {
  const current = { newLimit: 31, reviewLimit: 64, masteryCount: 7,
    shortcuts: { easy: 'Q', good: '2', hard: '3', wrong: '4' },
    lists: { custom: { reviewLimit: 8, newLimit: -1, masteryCount: 2, notify: false } } }
  const scoped = vocabStudyPlanForList(current, 'custom')
  assert.equal(scoped.newLimit, 31)
  assert.equal(scoped.reviewLimit, 8)
  assert.equal(scoped.masteryCount, 2)
  assert.equal(scoped.notify, false)
  assert.equal(scoped.shortcuts.easy, 'Q')
  assert.equal(vocabStudyPlanForList(current, 'default').reviewLimit, 64)
  const progress = buildVocabularyProgress({ listId: 'custom', items: [], plan: scoped })
  assert.deepEqual(progress.config, {
    activeListId: 'custom', dailyNew: 31, reviewLimit: 8, masteryCount: 2,
    notify: false, theme: 'auto', shortcuts: current.shortcuts
  })
})

test('CSV honors unquoted delimiters and normalizes line breaks in quoted fields', () => {
  const semicolon = '\r\n\uFEFFword;meaning;"example, with\ta tab"\r\nalpha;"第一行\r\n第二行";example\r\n'
  const csv = '\uFEFFword,meaning,example\r\nalpha,"第一行\r\n第二行","He said ""hello"", today"\r\n'
  assert.equal(parseVocabularyFile('words.csv', semicolon).get('alpha').definition, '第一行\n第二行')
  assert.equal(parseVocabularyFile('words.csv', csv).get('alpha').example, 'He said "hello", today')
  assert.throws(() => parseVocabularyFile('words.csv', 'word,meaning\nalpha,"open'), /未闭合/)
})

test('CSV uses original positional columns for unfamiliar headers and keeps optional fields', () => {
  const partial = 'word,translation,example\nwaterproof,防水,waterproof jacket'
  assert.equal(parseVocabularyFile('words.csv', partial).get('waterproof').definition, '防水')
  const aliased = 'target,meaning,example,phonetic,freq\nwaterproof,防水,waterproof jacket,/ˈwɔːtəpruːf/,0.6'
  const entries = parseVocabularyFile('words.csv', aliased)
  assert.deepEqual([...entries.keys()], ['waterproof'])
  assert.deepEqual(entries.get('waterproof'), {
    term: 'waterproof', definition: '防水', example: 'waterproof jacket', phonetic: 'ˈwɔːtəpruːf', freq: 0.6
  })
  assert.equal(parseVocabularyFile('words.csv', 'waterproof,防水\ncotton,棉花').size, 2)
})

test('old v1 progress receives the same precise error from both import entry points', () => {
  const json = JSON.stringify({ version: '1', config: {}, words: [{ word: 'alpha', meaning: 'A' }], reviewQueue: ['alpha'] })
  assert.throws(() => parseVocabularyFile('words.json', json), /不支持 v1 进度备份/)
  assert.throws(() => parseVocabularyProgress(json), /不支持 v1 进度备份/)
})

test('an acknowledged empty legacy default is restored as explicitly cleared', () => {
  for (const envelopes of [
    { 'vocab.words': { state: 'present', data: [] } },
    { 'vocab.words': { state: 'cleared' } },
    { 'vocab.lists': { data: { default: { words: [] } } } }
  ]) {
    const progress = parseVocabularyProgress(JSON.stringify({ envelopes }))
    assert.equal(progress.lists[0].listId, 'default')
    assert.equal(progress.lists[0].cleared, true)
    assert.deepEqual(progress.lists[0].words, [])
  }
})

test('the general import can route wordlists, progress and full backups independently of the file name', () => {
  const file = 'selected.json'
  const words = [{ word: 'alpha', meaning: 'A' }]
  assert.equal(parseVocabularyImport(file, JSON.stringify(words)).entries.get('alpha').definition, 'A')
  const progress = { type: 'progress', version: '2', listId: 'custom', config: {}, words }
  assert.equal(parseVocabularyImport(file, JSON.stringify(progress)).progress.listId, 'custom')
  const backup = { envelopes: { 'vocab.words': { data: words } } }
  const imported = parseVocabularyImport(file, JSON.stringify(backup))
  assert.equal(imported.progress.lists[0].listId, 'default')
  assert.deepEqual(imported.backup, backup)
})

test('our progress export is readable with missing definitions and normalizes or omits IPA', () => {
  const items = [{ id: 'a', term: ' alpha ', phonetic: ' /ˈæl.fə/ ' }, { id: 'b', term: 'beta', definition: ' B ', phonetic: { value: 'ignored' } }]
  const exported = buildVocabularyProgress({ items, listId: 'custom', metadata: { b: { phonetic: 'stale' } } })
  assert.deepEqual(exported.words.map(({ word, meaning, phonetic }) => [word, meaning, phonetic]), [
    ['alpha', '待补充释义', 'ˈæl.fə'], ['beta', 'B', undefined]
  ])
  assert.equal(Object.hasOwn(exported.words[1], 'phonetic'), false)
  assert.equal(parseVocabularyProgress(JSON.stringify(exported)).words.length, 2)
})
