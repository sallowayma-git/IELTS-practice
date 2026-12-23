import { applyUiLocale } from '../../../apps/writing-vue/src/i18n/index.js'
import assert from 'node:assert/strict'
import { test } from 'node:test'
import {
  UNCATEGORIZED,
  beginMistakeClipboardWrite,
  kindKey,
  mistakeMarkdown,
  mistakeScope,
  questionLabel
} from '../../../apps/writing-vue/src/modules/mistake-book/mistakeBook.js'

const reasons = new Map([['synonym', '同义替换'], ['vocab', '词汇']])
const filters = { activity: '', kind: '', reason: '', start: '', end: '' }

function mistake(attemptId, attrs = {}) {
  return {
    attemptId,
    assetId: 'reading-1',
    activity: 'reading',
    questionId: 'q1',
    questionKind: 'matching',
    title: 'Urban transport',
    completedAt: '2026-11-20T12:00:00',
    answer: 'B',
    reasonIds: [],
    note: '',
    ...attrs
  }
}

test('legacy local clocks and paired desktop dates stay within their own day', () => {
  const date = '2026-11-20'
  const withinDay = { ...filters, start: date, end: date }
  for (const clock of ['00:01:00', '23:59:00']) {
    const row = mistake(clock, { completedAt: `${date} ${clock}` })
    assert.equal(mistakeScope([row], reasons, withinDay).total, 1)
  }
  const previous = globalThis.window
  globalThis.window = { __LAN_MODE__: true, __LAN_TIME_ZONE__: 'America/Los_Angeles' }
  try {
    const row = mistake('remote', { completedAt: '2026-11-21T07:59:00Z' })
    assert.equal(mistakeScope([row], reasons, withinDay).total, 1)
  } finally {
    if (previous === undefined) delete globalThis.window
    else globalThis.window = previous
  }
})

test('represents each question by the latest distinct miss within dates, and keeps the reason denominator fixed', () => {
  const older = mistake('older', { completedAt: '2026-11-19T12:00:00', reasonIds: ['vocab'], note: 'Earlier answer' })
  const newest = mistake('newest', { reasonIds: ['synonym', 'vocab', 'vocab'], note: 'Later answer' })
  const uncategorized = mistake('newest', { questionId: 'q2', reasonIds: ['removed'] })
  const outOfScope = mistake('out-of-scope', { completedAt: '2026-11-21T12:00:00', reasonIds: ['vocab'] })
  const listening = mistake('listening', { activity: 'listening', reasonIds: ['vocab'] })
  const rows = [older, newest, uncategorized, { ...newest }, outOfScope, listening]
  const filtered = mistakeScope(rows, reasons, { ...filters, activity: 'reading', end: '2026-11-20', reason: 'synonym' })

  assert.equal(filtered.categories.find(group => group.id === 'vocab').count, 1)
  assert.equal(filtered.total, 2)
  assert.equal(filtered.attempts, 3)
  assert.deepEqual(filtered.rows.map(row => row.current), [newest])
  assert.deepEqual(filtered.rows[0].attempts, [newest, older])
  assert.equal(filtered.categories.find(group => group.id === 'synonym').ratio, 0.5)
  assert.equal(filtered.categories.find(group => group.id === UNCATEGORIZED).count, 1)

  const previous = mistakeScope(rows, reasons, { ...filters, kind: kindKey(older), end: '2026-11-19' })
  assert.deepEqual(previous.rows.map(row => row.current), [older])
})

test('keeps revised assets separate, without blending unverified legacy attempts into them', () => {
  const first = mistake('first', { assetFingerprint: 'fp-a', assetRevision: 1 })
  const updatedMetadata = mistake('second', { assetFingerprint: 'fp-a', assetRevision: 2 })
  const changed = mistake('third', { assetFingerprint: 'fp-b', assetRevision: 2 })
  const revisionOnly = mistake('fourth', { assetRevision: 2 })
  const legacy = mistake('fifth')
  const state = mistakeScope([first, updatedMetadata, changed, revisionOnly, legacy], reasons, filters)

  assert.equal(state.total, 4)
  assert.equal(state.attempts, 5)
  assert.deepEqual(state.rows.find(row => row.attempts.length === 2).attempts, [updatedMetadata, first])
})

test('exports every selected row in list order and uses the verified display label when present', () => {
  const rows = Array.from({ length: 23 }, (_, index) => ({
    occurrence: mistake(`run-${index}`, { title: `Record ${index}`, note: 'First line\nSecond line' }),
    detail: index === 0 ? { questionLabel: '17', versionUnverified: true, stem: 'A _blank_', correctAnswer: ['C', 'D'], options: [{ label: 'C', text: 'Bus' }] } : { missing: '材料不可用' },
    reason: '同义替换',
    count: 2
  }))
  const markdown = mistakeMarkdown(rows)

  assert.equal(questionLabel(rows[0].occurrence), '题目 q1')
  assert.equal(markdown.match(/^## /gm).length, 23)
  assert.ok(markdown.indexOf('Record 19') < markdown.indexOf('Record 22'))
  assert.match(markdown, /Record 0 · 第 17 题/)
  assert.match(markdown, /Record 22 · 题目 q1/)
  assert.ok(markdown.includes('A \\_blank\\_'))
  assert.match(markdown, /C：Bus/)
  assert.match(markdown, /正确答案：C \/ D/)
  assert.match(markdown, /题源版本：历史题卷版本未核验，当前题源仅供参考。/)
  assert.equal(markdown.match(/题源版本/g).length, 1)
  assert.match(markdown, /题级笔记：First line\n  Second line/)
  assert.match(markdown, /材料状态：材料不可用/)
})

test('starts clipboard write before Markdown resolves and handles unsupported or denied writes', async () => {
  let provideMarkdown
  const markdown = new Promise(resolve => { provideMarkdown = resolve })
  let writtenItem
  class Item {
    constructor(types) { this.types = types }
  }
  const clipboard = { write(items) { [writtenItem] = items; return writtenItem.types['text/plain'] } }

  const started = beginMistakeClipboardWrite(markdown, clipboard, Item)
  assert.ok(writtenItem instanceof Item)
  provideMarkdown('# 错题本')
  assert.equal(await started, true)
  assert.equal(await (await writtenItem.types['text/plain']).text(), '# 错题本')
  assert.equal(beginMistakeClipboardWrite(markdown, {}, Item), null)
  assert.equal(await beginMistakeClipboardWrite(markdown, { write: () => Promise.reject(new Error('denied')) }, Item), false)
})


test('localizes mistake book labels and Markdown while keeping learner and source material', () => {
  const occurrence = mistake('english-attempt', { title: 'Cambridge passage', questionId: 'q2', answer: 'two peoples', note: '原来的笔记' })
  const entries = [{
    occurrence, count: 1, reason: '词汇', detail: {
      stem: 'There were ______ people.', correctAnswer: ['two people'],
      missingKey: 'history.the-question-bank-changed-and-the'
    }
  }]
  try {
    applyUiLocale('en-US')
    assert.equal(questionLabel(occurrence), 'Question q2')
    const markdown = mistakeMarkdown(entries)
    assert.match(markdown, /^# Mistake book/)
    assert.match(markdown, /Your answer: two peoples/)
    assert.match(markdown, /Correct answer: two people/)
    assert.match(markdown.replaceAll('\\_', '_'), /There were ______ people[.]/)
    assert.match(markdown, /词汇/)
    assert.match(markdown, /原来的笔记/)
    assert.match(markdown, /Material status: The question bank changed/)
  } finally {
    applyUiLocale('zh-CN')
  }
  assert.equal(questionLabel(occurrence), '题目 q2')
  assert.match(mistakeMarkdown(entries), /材料状态：题库版本已变化/)
})
