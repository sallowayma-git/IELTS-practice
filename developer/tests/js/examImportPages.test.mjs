import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { test } from 'node:test'

const load = (path) => import(new URL(`../../../apps/writing-vue/src/modules/authoring/import/${path}`, import.meta.url))
const { findGutter, pageText } = await load('textLayout.js')
const { needsImage } = await load('pageSelection.js')
const { examImportMessages } = await load('../../../i18n/messages/exam-import.js')

const item = (str, x, y, width = 200) => ({ str, transform: [10, 0, 0, 10, x, y], width, height: 10 })
const column = (name, x) => Array.from({ length: 10 }, (_, i) => item(`${name}${i}`, x, 700 - i * 14))

test('a single column reads top to bottom and keeps paragraph gaps', () => {
  const items = [item('third', 50, 600), item('second', 50, 686), item('world', 95, 700, 40), item('hello', 50, 700, 40)]
  assert.equal(pageText(items, 600), 'hello world\nsecond\n\nthird')
})

test('two columns read left then right, below a full-width title', () => {
  const items = [...column('right', 320), ...column('left', 60), item('TITLE', 100, 760, 400)]
  const lines = pageText(items, 600).split('\n').filter(Boolean)
  assert.deepEqual([lines[0], lines[1], lines[10], lines[11]], ['TITLE', 'left0', 'left9', 'right0'])
})

test('full-width lines below the columns do not hide them, and stay whole', () => {
  const wide = Array.from({ length: 7 }, (_, i) => [item(`wide${i}`, 60, 540 - i * 14, 230), item('end', 294, 540 - i * 14, 226)]).flat()
  const lines = pageText([...column('right', 320), ...column('left', 60), ...wide], 600).split('\n').filter(Boolean)
  assert.deepEqual([lines[0], lines[9], lines[10], lines[20]], ['left0', 'left9', 'right0', 'wide0 end'])
})

test('one column set word by word is not two columns', () => {
  const words = Array.from({ length: 20 }, (_, row) => Array.from({ length: 10 }, (_, i) => item(`w${row}-${i}`, 60 + i * 48, 700 - row * 14, 44))).flat()
  assert.match(pageText(words, 600), /^w0-0 w0-1 .*w0-9\nw1-0 /)
})

test('a table with narrow cells is read row by row', () => {
  const cells = [...column('name', 60), ...column('fee', 400)].map((cell) => ({ ...cell, width: 40 }))
  assert.equal(findGutter(cells.map((c) => ({ x: c.transform[4], y: c.transform[5], width: c.width, height: 10 })), 600), null)
  assert.match(pageText(cells, 600), /^name0 +fee0\n/)
})

const names = (name, count) => Array.from({ length: count }, (_, i) => `${name}${i}`)
const words = (items) => pageText(items, 600).split(/\s+/)

test('columns stay apart however many full-width lines share the page', () => {
  for (let count = 0; count <= 40; count += 1) {
    const wide = names('wide', count).map((name, i) => item(name, 60, 540 - i * 14, 460))
    const expected = [...names('left', 10), ...names('right', 10), ...names('wide', count)]
    assert.deepEqual(words([...wide, ...column('right', 320), ...column('left', 60)]), expected, `${count} lines`)
  }
})

test('a full-width numbered line below the columns keeps its number', () => {
  const numbered = [item('27', 60, 540, 10), item('question', 85, 540, 430)]
  assert.deepEqual(words([...column('right', 320), ...column('left', 60), ...numbered]).slice(-3), ['right9', '27', 'question'])
})

test('full-width paragraphs below the columns stay apart', () => {
  const paragraphs = [item('one', 60, 540, 460), item('end', 60, 526, 90), item('two', 60, 500, 460)]
  assert.match(pageText([...column('right', 320), ...column('left', 60), ...paragraphs], 600), /right9\n\none\nend\n\ntwo$/)
})

test('a heading of the full-width text below the columns follows the right column', () => {
  const below = [item('Questions', 60, 530, 90), item('wide', 60, 512, 460), item('more', 60, 498, 460)]
  for (const longer of [0, 1, 4]) {
    const left = names('left', 10 + longer).map((name, i) => item(name, 60, 700 + (longer - i) * 14))
    const right = column('right', 320).map((box, i) => ({ ...box, transform: [10, 0, 0, 10, 320, 700 + (longer - i) * 14] }))
    const expected = [...names('left', 10 + longer), ...names('right', 10), 'Questions', 'wide', 'more']
    assert.deepEqual(words([...below, ...right, ...left]), expected, `left column ${longer} lines longer`)
  }
})

test('the end of a longer left column stays in it above full-width text', () => {
  const left = [...column('left', 60), item('left10', 60, 560, 60)]
  const items = [...left, ...column('right', 320).slice(0, 4), item('wide', 60, 530, 460)]
  assert.deepEqual(words(items), [...names('left', 11), ...names('right', 4), 'wide'])
})

test('a slanted watermark follows the text, and a rotated page is still read', () => {
  const slanted = { str: 'WATERMARK', transform: [28, 28, -28, 28, 150, 560], width: 400, height: 40 }
  const items = [slanted, ...column('right', 320), ...column('left', 60)]
  assert.deepEqual(words(items), [...names('left', 10), ...names('right', 10), 'WATERMARK'])
  assert.equal(pageText([{ ...item('sideways', 60, 700), transform: [0, 10, -10, 0, 60, 700] }], 600), 'sideways')
})

test('a short last column is read after the first', () => {
  const items = [...column('left', 60), ...column('right', 320).slice(0, 3)]
  assert.deepEqual(words(items), [...names('left', 10), ...names('right', 3)])
})

test('choice questions in two columns are not mixed by their short options', () => {
  const side = (name, x) => Array.from({ length: 4 }, (_, q) => [
    item(`${name}${q}`, x, 700 - q * 80, 10), item('stem', x + 20, 700 - q * 80, 200), item('stem', x + 20, 686 - q * 80, 190),
    ...['A', 'B', 'C'].flatMap((label, i) => [item(label, x + 20, 672 - q * 80 - i * 14, 7), item('option', x + 40, 672 - q * 80 - i * 14, 60)])
  ]).flat()
  const found = words([...side('R', 320), ...side('L', 60)]).filter((word) => /^[LR]\d$/.test(word))
  assert.deepEqual(found, [...names('L', 4), ...names('R', 4)])
})

test('tables are read row by row below full-width instructions', () => {
  const table = (rows, columns, pitch, width) => Array.from({ length: rows * columns }, (_, i) =>
    item(`cell${i}`, 60 + (i % columns) * pitch, 640 - Math.floor(i / columns) * 14, width))
  const instructions = names('line', 3).map((name, i) => item(name, 60, 700 - i * 14, 470))
  for (const [rows, columns, pitch, width] of [[10, 4, 120, 100], [10, 3, 164, 152], [8, 2, 245, 150]]) {
    const expected = [...names('line', 3), ...names('cell', rows * columns)]
    assert.deepEqual(words([...table(rows, columns, pitch, width), ...instructions]), expected, `${columns} columns`)
  }
})

test('every import error has its own wording in both languages', () => {
  const read = (path) => readFileSync(new URL(`../../../${path}`, import.meta.url), 'utf8')
  const backend = ['crates/ielts-application/src/exam_import/mod.rs', 'crates/ielts-application/src/exam_import/request.rs',
    'src-tauri/src/commands/exam_import.rs', 'apps/writing-vue/src/modules/authoring/import/pdfPages.js'].map(read).join('\n')
  const raised = new Set(backend.match(/(?<=["'])(?:import\.[a-z_]+|ai\.configuration)(?=["'])/g))
  raised.delete('import.cancelled')
  const panel = read('apps/writing-vue/src/modules/authoring/import/ImportPanel.vue')
  const known = panel.match(/KNOWN_ERRORS = \[([^\]]+)\]/)[1].match(/[\w.]+/g)
  assert.deepEqual([...raised].map((code) => code.replace('import.', '')).sort(), known.sort())
  for (const name of known) assert.equal(examImportMessages[`exam-import.error-${name}`]?.filter(Boolean).length, 2, name)
  assert.match(panel, /name === 'ai_failed' \? `\$\{text\} \$\{failure\.value\.message\}`/, "the provider's detail stays visible")
  assert.doesNotMatch(panel, /v-html/)
})

test('only scanned, pictured and listening layout pages need an image', () => {
  const prose = 'The passage continues with ordinary words. '.repeat(10)
  const reading = { activity: 'reading' }
  const listening = { activity: 'listening' }
  assert.equal(needsImage('', { ...reading, hasPicture: true }), true)
  assert.equal(needsImage('', reading), false, 'a blank page')
  assert.equal(needsImage('Answers 1 A 2 B', reading), false, 'a short text answer key')
  assert.equal(needsImage(prose, reading), false)
  assert.equal(needsImage(`${prose} Label the\nmap below.`, reading), true)
  assert.equal(needsImage(`${prose} Complete the\ntable below.`, reading), true)
  assert.equal(needsImage(`${prose} Complete the flow-chart below.`, reading), true)
  assert.equal(needsImage(`${prose} Complete the summary below.`, reading), false)
  assert.equal(needsImage(`${prose} Complete the table below.`, listening), true)
  assert.equal(needsImage(prose, { ...listening, hasPicture: true }), true)
})
