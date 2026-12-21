<script>
import { h } from 'vue'
import { parseMarkdown } from './markdown.js'

// Renders the parser's tree as VNodes. Text only ever becomes text nodes.
const INLINE_TAGS = { strong: 'strong', em: 'em' }

function inline(nodes) {
  return nodes.map((node) => {
    if (node.type === 'text') return node.text
    if (node.type === 'br') return h('br')
    if (node.type === 'code') return h('code', node.text)
    return h(INLINE_TAGS[node.type], inline(node.children))
  })
}

function block(node) {
  switch (node.type) {
    case 'h': return h(`h${node.level}`, inline(node.inline))
    case 'quote': return h('blockquote', [h('p', inline(node.inline))])
    case 'ul':
    case 'ol': return h(node.type, node.items.map((item) => h('li', inline(item))))
    case 'pre': return h('pre', { tabindex: 0 }, [h('code', node.text)])
    default: return h('p', inline(node.inline))
  }
}

export default {
  name: 'MarkdownView',
  props: { source: { type: String, default: '' } },
  setup(props) {
    return () => h('div', { class: 'co-prose' }, parseMarkdown(props.source).map(block))
  }
}

</script>
