import assert from 'node:assert/strict'
import { test } from 'node:test'
import { catalog, choicePool, choices, normalize, status } from '../../../apps/writing-vue/src/modules/vocabulary/paraphrase/expressions.js'

const pair = (from, to, kind = 'word') => ({ from, to, kind })

test('stable filter IDs keep the original keys of vocabulary progress and notes', () => {
  const source = { source: 'reading', sourceId: 'passage', term: 'Centre!', gloss: '中心' }
  const [word, paraphrase, unknown] = catalog([
    source,
    { ...source, alternative: 'HUB', difficulty: '进阶', detail: { kind: '单词替换' } },
    { ...source, alternative: 'focus', difficulty: 'future', detail: { kind: 'future' } }
  ])
  assert.equal(word.key, '["word","centre","中心"]')
  assert.equal(word.kind, 'meaning')
  assert.equal(paraphrase.key, '["pair","centre","hub"]')
  assert.equal(paraphrase.kind, 'word')
  assert.equal(paraphrase.difficulty, 'advanced')
  assert.equal(unknown.kind, 'future')
  assert.equal(unknown.difficulty, 'future')
  assert.equal(status({}, 40), 'new')
  assert.equal(status({ attempts: 3, streak: 3, due: 41 }, 40), 'mastered')
  assert.equal(status({ attempts: 3, streak: 3, due: 40 }, 40), 'due')
})

test('both directions exclude every equivalent answer, the prompt, and normalized duplicates', () => {
  const source = pair('centre', 'hub')
  const rows = [
    source, pair('Centre!', 'middle'), pair('node', 'Hub.'), pair('swap', 'centre'),
    pair('hub', 'duplicate'), pair('help', 'assist'), pair('Help?', 'Assist!'),
    pair('build', 'construct'), pair('supply', 'provide'), pair('other', 'fallback', 'phrase')
  ]
  for (const reverse of [false, true]) {
    const pool = choicePool(rows, reverse)
    const invalid = reverse ? ['hub', 'node', 'other'] : ['centre', 'middle', 'fallback']
    for (let i = 0; i < 50; i++) {
      const values = choices(source, pool).map(normalize)
      assert.equal(new Set(values).size, 4)
      assert.ok(values.includes(reverse ? 'centre' : 'hub'))
      assert.ok(invalid.every(term => !values.includes(term)))
    }
  }
})

test('small pools fill from other kinds and never offer a second correct answer', () => {
  const item = pair('one', 'first')
  const rows = [item, pair('one', 'primary'), pair('two', 'second', 'ordinal'), pair('three', '')]
  assert.deepEqual(choices(item, choicePool(rows)).sort(), ['first', 'second'])
  assert.deepEqual(choices(item, choicePool(rows.slice(0, 2))), ['first'])
})

test('drawing the next question only reads the current row and a bounded sample of indexed candidates', () => {
  for (const count of [1_000, 10_000]) {
    let reads = 0
    const rows = Array.from({ length: count }, (_, i) => ({
      kind: 'phrase', get from() { reads++; return 'q' + i }, get to() { reads++; return 'a' + i }
    }))
    const pool = choicePool(rows)
    reads = 0
    let probes = 0
    const options = pool.byKind.get('phrase')
    pool.byKind.set('phrase', new Proxy(options, {
      get(target, field) {
        if (field !== 'length') probes++
        return target[field]
      }
    }))
    for (let i = 0; i < 100; i++) assert.equal(choices(rows[i], pool).length, 4)
    assert.ok(reads <= 300)
    assert.ok(probes <= 400)
  }
})
