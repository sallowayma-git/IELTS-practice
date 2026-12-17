import assert from 'node:assert/strict'
import { test } from 'node:test'
import { applyUiLocale, uiLocale } from '../../../apps/writing-vue/src/i18n/index.js'
import { buildShareableWordList, buildVocabularyProgress, indexCoreVocabulary, orderCoreVocabulary, parseVocabularyFile, parseVocabularyImport, parseVocabularyProgress, projectLegacyReadingPhonetic, stageVocabularyImport } from '../../../apps/writing-vue/src/modules/vocabulary/vocabFileIO.js'
import { DEFAULT_VOCAB_STUDY_PLAN, mergeVocabStudyPlanEdits, vocabStudyPlanForList } from '../../../apps/writing-vue/src/modules/vocabulary/vocabStudyPlan.js'

test('Atlas progress preserves duplicate reviews for Rust and identifies invalid rows', () => {
  const parse = entry => parseVocabularyProgress(JSON.stringify({
    type: 'progress', version: '0.6.2-fix', listId: 'default', config: {},
    words: [{ word: 'contaminate', meaning: '污染' }, entry]
  }))
  const result = parse({ word: 'Contaminate.', meaning: '污染', correctCount: 20, lastReviewed: 1700000000000 })
  assert.equal(result.words.length, 2)
  assert.equal(result.words[1].correctCount, 20)
  assert.equal(result.words[1].lastReviewed, '2023-11-14T22:13:20.000Z')
  assert.throws(() => parse({ word: 'apple' }), /2.*apple/)
  assert.throws(() => parse({ word: '...', meaning: 'bad' }), /2/)
  assert.throws(() => parse({ word: 'a'.repeat(201), meaning: 'bad' }), /2/)
})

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

test('progress export keeps schedule metadata', () => {
  const word = { reviewHistory: [{ grade: 3 }] }
  const exported = buildVocabularyProgress({ listId: 'default', items: [{ id: 'w', term: 'apple', definition: '苹果',
    review: { stability: 8.2, difficulty: 4.5, intervalDays: 8, lastGrade: 2, correctCount: 3, lapses: 1 } }],
    metadata: { w: { reviewHistory: word.reviewHistory } } })
  const [out] = exported.words
  assert.equal(out.box, undefined)
  assert.equal(out.easeFactor, undefined)
  assert.equal(out.repetitions, undefined)
  assert.deepEqual([out.stability, out.difficulty, out.lastGrade], [8.2, 4.5, 2])
  assert.deepEqual([out.interval, out.correctCount, out.lapses], [8, 3, 1], 'older releases can still import the file')
  assert.deepEqual(out.reviewHistory, [{ grade: 3 }])
  const [back] = parseVocabularyProgress(JSON.stringify(exported)).words
  assert.deepEqual([back.stability, back.difficulty, back.lastGrade, back.easeFactor], [8.2, 4.5, 2, null])
})

test('a backup from an older release still previews with its ease factor and repetitions', () => {
  const old = { type: 'progress', version: '0.6.2-fix', listId: 'default', config: {}, words: [{
    word: 'apple', meaning: '苹果', easeFactor: 2.3, repetitions: 4, interval: 15, correctCount: 4 }] }
  const [word] = parseVocabularyProgress(JSON.stringify(old)).words
  assert.deepEqual([word.easeFactor, word.repetitions, word.interval, word.stability], [2.3, 4, 15, null])
})

test('importance and difficulty flags survive word-list import and progress export', () => {
  const tsv = '单词\t释义\t重要度\norchard\t果园\t3\narc\t弧线\t0\npear\t梨\t9'
  const words = parseVocabularyFile('words.tsv', tsv)
  assert.equal(words.get('orchard').importance, 3)
  assert.equal(words.get('arc').importance, 0)
  assert.equal(words.get('pear').importance, undefined)

  const [row] = parseVocabularyFile('words.json', JSON.stringify({ entries: [{
    term: 'orchard', importance: 3, pronunciationRisk: true, spellingRisk: false
  }] })).values()
  const progress = buildVocabularyProgress({ listId: 'custom', items: [row] })
  const [restored] = parseVocabularyProgress(JSON.stringify(progress)).words
  assert.equal(restored.importance, 3)
  assert.equal(restored.pronunciationRisk, true)
  assert.equal(restored.spellingRisk, false)
})

test('shareable wordlists round-trip scoped content and omit review progress and notes', () => {
  const word = { term: 'arc', normalizedTerm: 'arc', definition: '曲线', phonetic: '/ɑːk/', freq: 0, example: 'An arc.',
    pronunciationRisk: true, spellingRisk: false, review: { correctCount: 1 }, note: 'private' }
  const exported = buildShareableWordList([word], 'custom', '我的词表')
  assert.equal(exported.type, 'wordlist')
  assert.equal(exported.name, '我的词表')
  assert.equal(exported.category, 'external')
  assert.deepEqual(exported.entries, [{
    word: 'arc', meaning: '曲线', example: 'An arc.', phonetic: 'ɑːk', freq: 0, pronunciationRisk: true, spellingRisk: false
  }])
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

test('a new optional column name can be the first word in a headerless file', () => {
  const cases = [
    ['words.csv', 'importance,重要性\norchard,果园', 'importance'],
    ['words.tsv', 'topic\t主题\norchard\t果园', 'topic'],
    ['words.txt', 'synonymGroup\t同替组\norchard\t果园', 'synonymgroup']
  ]
  for (const [filename, source, first] of cases) {
    assert.deepEqual([...parseVocabularyFile(filename, source).keys()], [first, 'orchard'])
  }
})

test('legacy and reversed bilingual vocabulary columns import under either UI language', () => {
  const cases = [
    ['legacy.csv', '\uFEFF释义,单词\r\n水果,apple\r\n'],
    ['legacy.tsv', '释义\t单词\n水果\tapple'],
    ['new.csv', 'Definition,Term\n水果,apple'],
    ['new.tsv', 'Meaning\tWord\n水果\tapple'],
    ['no-header.txt', 'apple\t水果'],
    ['share.json', JSON.stringify(buildShareableWordList([{ term: 'apple', definition: '水果' }], 'all', '词表'))]
  ]
  const previous = uiLocale.value
  try {
    for (const locale of ['en-US', 'zh-CN']) {
      applyUiLocale(locale)
      for (const [filename, source] of cases) {
        const entries = parseVocabularyImport(filename, source).entries
        assert.deepEqual([...entries.keys()], ['apple'], `${locale} ${filename}`)
        assert.equal(entries.get('apple').definition, '水果', `${locale} ${filename}`)
      }
    }
  } finally {
    applyUiLocale(previous)
  }
})

test('old v1 progress receives the same precise error from both import entry points', () => {
  const json = JSON.stringify({ version: '1', config: {}, words: [{ word: 'alpha', meaning: 'A' }], reviewQueue: ['alpha'] })
  assert.throws(() => parseVocabularyFile('words.json', json), /不支持 v1 进度备份/)
  assert.throws(() => parseVocabularyProgress(json), /不支持 v1 进度备份/)
})

test('the general import can route wordlists and progress independently of the file name', () => {
  const file = 'selected.json'
  const words = [{ word: 'alpha', meaning: 'A' }]
  assert.equal(parseVocabularyImport(file, JSON.stringify(words)).entries.get('alpha').definition, 'A')
  const progress = { type: 'progress', version: '2', listId: 'custom', config: {}, words }
  assert.equal(parseVocabularyImport(file, JSON.stringify(progress)).progress.listId, 'custom')
  const progressFile = JSON.stringify({ envelopes: { 'vocab.words': { data: words } } })
  assert.throws(() => parseVocabularyImport(file, progressFile))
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
