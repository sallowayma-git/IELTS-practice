import assert from 'node:assert/strict'
import { test } from 'node:test'
import { parseInline, parseMarkdown } from '../../../apps/writing-vue/src/modules/coach-core/markdown.js'

const textOf = (nodes) => nodes.map((node) => node.text ?? textOf(node.children ?? [])).join('')

test('raw html stays a text node', () => {
  const [block] = parseMarkdown('<img src=x onerror=alert(1)>')
  assert.equal(block.type, 'p')
  assert.deepEqual(block.inline, [{ type: 'text', text: '<img src=x onerror=alert(1)>' }])
})

test('html inside emphasis, quotes and lists never becomes structure', () => {
  const blocks = parseMarkdown('**<b>x</b>**\n\n> <script>1</script>\n\n- <i>a</i>')
  assert.equal(textOf(blocks[0].inline), '<b>x</b>')
  assert.equal(textOf(blocks[1].inline), '<script>1</script>')
  assert.equal(textOf(blocks[2].items[0]), '<i>a</i>')
})

test('headings, lists, quotes and inline marks', () => {
  const blocks = parseMarkdown('# A\n#### B\n\n1. one\n2) two\n\n- x\n  more\n\n> q1\n> q2\n\n`c` *e* **s**')
  assert.deepEqual(blocks.map((b) => b.type === 'h' ? `h${b.level}` : b.type), ['h3', 'h4', 'ol', 'ul', 'quote', 'p'])
  assert.equal(blocks[2].items.length, 2)
  assert.deepEqual(blocks[3].items[0].map((n) => n.type), ['text', 'br', 'text'])
  assert.deepEqual(blocks[4].inline.map((n) => n.type), ['text', 'br', 'text'])
  assert.deepEqual(blocks[5].inline.map((n) => n.type), ['code', 'text', 'em', 'text', 'strong'])
})

test('soft line breaks and unfinished marks while streaming', () => {
  assert.deepEqual(parseMarkdown('a\nb')[0].inline.map((n) => n.type), ['text', 'br', 'text'])
  assert.equal(textOf(parseInline('half **open')), 'half **open')
  assert.equal(parseMarkdown('').length, 0)
})
