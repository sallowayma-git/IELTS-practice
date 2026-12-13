import { explanationFor, questionContent } from '@/api/mistake-book-detail.js'
import { normalizeQuestionId } from '@/modules/practice-reading/readingQuestionIds'

const labels = {
  matching: '配对题', summary_completion: '摘要填空', single_choice: '单选题',
  true_false_not_given: '判断题 · T / F / NG', yes_no_not_given: '观点判断 · Y / N / NG',
  table_completion: '表格填空', sentence_completion: '句子填空', multi_choice: '多选题',
  multiple_choice: '选择题', short_answer: '简答题', diagram_completion: '图示填空',
  notes_completion: '笔记填空', flow_chart_completion: '流程图填空', classification: '分类题'
}

// Parse inside an inert template. Only plain text goes into the reading pane.
function paragraphs(payload) {
  return (payload.passage?.blocks || []).flatMap(block => {
    const template = document.createElement('template')
    template.innerHTML = block.html || block.bodyHtml || ''
    const root = template.content
    root.querySelectorAll('script,style,select,button,textarea,iframe,object,template').forEach(node => node.remove())
    root.querySelectorAll('p,div,li,br,h1,h2,h3,h4,td,tr,section,article').forEach(node => {
      node.before('\n')
      node.after('\n')
    })
    return root.textContent.split(/\n+/).map(s => s.replace(/\s+/g, ' ').trim()).filter(Boolean)
  })
}

const normalize = text => text.toLowerCase().replace(/[^a-z0-9]+/g, ' ').trim()

// A word answer can occur many times. Only follow an explicit quote in the
// explanation when the full fragment is unambiguous within the passage.
export function evidenceIndex(explanation, lines) {
  const quotes = [...explanation.matchAll(/["“]([^"”\n]+)["”]|(?:^|\n)原文[：:]\s*([^\n]+)/g)]
    .map(match => normalize(match[1] || match[2]))
    .filter(text => text.split(' ').length >= 5)
    .sort((a,b) => b.length - a.length)
  for (const quote of quotes) {
    const found = lines.flatMap((line, i) => (' ' + line + ' ').includes(' ' + quote + ' ') ? [i] : [])
    if (found.length === 1) return found[0]
  }
  return -1
}

export function buildRecall(payload) {
  const passage = paragraphs(payload)
  const lines = passage.map(normalize)
  const groups = (payload.questionGroups || []).map(group => {
    const prompts = new Map()
    const items = []
    for (const key of group.questionIds || []) {
      const id = normalizeQuestionId(key)
      const content = questionContent(payload, id)
      if (content.options) {
        content.options = content.options.map(option => option.label === option.text ? { ...option, label: '' } : option)
      }
      const answer = payload.answerKey?.[id] ?? payload.answerKey?.[key]
      const text = explanationFor(payload, payload.reviewExplanations, id) || ''
      const translation = text.match(/题目翻译[：:]\s*([^\n]+)/)?.[1] || ''
      const explanation = text.replace(/题目翻译[：:]\s*[^\n]+/g, '')
        .replace(/^\s*答案[：:][^\n]*$/gm, '').trim()
      const question = {
        id, number: payload.questionDisplayMap?.[id] || id.replace(/^q/, ''),
        answer: Array.isArray(answer) ? answer.join(' / ') : answer,
        explanation, translation, evidence: evidenceIndex(explanation, lines)
      }
      const signature = JSON.stringify([content.stem, content.options])
      if (!prompts.has(signature)) prompts.set(signature, { ...content, questions: [] })
      prompts.get(signature).questions.push(question)
      items.push(question)
    }
    return {
      id: group.groupId || items[0]?.id,
      title: labels[group.kind] || '阅读理解',
      prompts: [...prompts.values()], items
    }
  }).filter(group => group.items.length)
  return { groups, passage, questions: groups.flatMap(group => group.items) }
}
