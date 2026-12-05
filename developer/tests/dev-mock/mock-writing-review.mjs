const wordChar = /[\p{L}\p{M}\p{N}]/u
const knownIssues = [
  { phrase: 'equips', context: 'must equips', kind: 'word_form', severity: 'error', fix: 'equip', note: '情态动词后用动词原形。' },
  { phrase: 'recieve', kind: 'spelling', severity: 'error', fix: 'receive', note: '注意字母顺序。' },
  { phrase: 'very big changes', kind: 'word_choice', severity: 'better', fix: 'substantial changes', note: '用更明确的程度词修饰 changes。' }
]

function locate(essay, phrase, minimum = 0) {
  const pattern = new RegExp(phrase.replace(/[.*+?^${}()|[\]\\]/g, '\\$&'), 'giu')
  pattern.lastIndex = minimum
  for (const match of essay.matchAll(pattern)) {
    const start = match.index
    const end = start + match[0].length
    const before = Array.from(essay.slice(Math.max(0, start - 2), start)).at(-1)
    const after = String.fromCodePoint(essay.codePointAt(end) ?? 0)
    if (!wordChar.test(before ?? '') && !wordChar.test(after)) {
      return { quote: essay.slice(start, end), start, end }
    }
  }
  return null
}

function openingExcerpt(essay) {
  const match = /\p{L}[\p{L}\p{M}\p{N}'’\-]*(?:[ \t]+\p{L}[\p{L}\p{M}\p{N}'’\-]*){2,5}/u.exec(essay)
  return match ? { quote: match[0], start: match.index, end: match.index + match[0].length } : null
}

function enclosingSentence(essay, start, end) {
  for (const match of essay.matchAll(/[^.!?。！？\r\n]+[.!?。！？]?/g)) {
    const sentence = match[0].trim()
    const sentenceStart = match.index + match[0].length - match[0].trimStart().length
    if (start >= sentenceStart && end <= sentenceStart + sentence.length) {
      return { sentence, sentenceStart }
    }
  }
  return null
}

export function mockWritingReviewFields(essay, { dataChecked = false } = {}) {
  const annotations = knownIssues.flatMap(({ phrase, context, ...item }) => {
    const contextRange = context ? locate(essay, context) : null
    const range = context && !contextRange ? null : locate(essay, phrase, contextRange?.start)
    return range ? [{ ...range, ...item, polarity: 'issue' }] : []
  })
  const opening = openingExcerpt(essay)
  if (opening && !annotations.some(({ start, end }) => opening.start < end && opening.end > start)) {
    annotations.push({ ...opening, kind: 'topic_sentence', polarity: 'good', note: '开头用完整的短语引出话题。' })
  }
  const chart = dataChecked ? locate(essay, 'the chart shows') : null
  if (chart && !annotations.some(({ start, end }) => chart.start < end && chart.end > start)) {
    annotations.push({ ...chart, kind: 'overview', polarity: 'good', note: '用简短结构介绍图表。' })
  }
  annotations.sort((left, right) => left.start - right.start)

  const skills = locate(essay, 'practical')
  const synonyms = skills ? [{
    term: skills.quote,
    start: skills.start,
    end: skills.end,
    pos: 'adj.',
    gloss: '实用的',
    alternatives: ['hands-on', 'applied', 'work-related']
  }] : []
  const basicSource = locate(essay, 'very big')
  const sentence = basicSource ? enclosingSentence(essay, basicSource.start, basicSource.end) : null
  const upgrades = sentence ? [{
    source: basicSource.quote,
    start: basicSource.start,
    end: basicSource.end,
    ...sentence,
    target: 'substantial',
    example: 'The council reported substantial changes in bus use.',
    reason: '更准确表达变化幅度，语体适合议论文。',
    collocations: ['substantial changes', 'substantial progress']
  }] : []
  const phrases = [
    { text: 'practical projects', gloss: '实践项目', example: 'Practical projects can prepare students for group assignments.', exampleZh: '实践项目能帮助学生为小组作业做准备。' },
    { text: 'apply theoretical knowledge', gloss: '应用理论知识', example: 'Workshop sessions let trainees apply theoretical knowledge to realistic tasks.', exampleZh: '工作坊让受训者把理论知识用于真实任务。' },
    { text: 'develop transferable skills', gloss: '培养可迁移技能', example: 'Group work can help students develop transferable skills.', exampleZh: '小组合作可以帮助学生培养可迁移技能。' }
  ]
  const topics = skills ? [{
    key: 'higher_education',
    labelZh: '高等教育',
    labelEn: 'Higher Education',
    chunks: phrases.map(chunk => {
      const range = locate(essay, chunk.text)
      return { ...chunk, ...(range ? { used: [range.start, range.end] } : {}), origin: 'bank' }
    })
  }] : []
  return {
    annotations: annotations.map((annotation, index) => ({ ...annotation, id: index + 1 })),
    lexical: { source: 'ai', synonyms, upgrades, topics }
  }
}
