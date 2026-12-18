export const normalize = text => text.toLowerCase().replace(/[^a-z0-9\u3400-\u9fff]+/g, ' ').trim()

export function catalog(entries) {
  const sources = new Map()
  return entries.map(entry => {
    const { source, sourceId, question: id, term: from, alternative, gloss } = entry
    const to = alternative || gloss
    const term = normalize(from)
    const key = JSON.stringify([alternative ? 'pair' : 'word', term, normalize(to)])
    const occurrence = JSON.stringify([source, sourceId, id, from, to, gloss])
    if (!sources.has(term)) sources.set(term, new Set())
    if (source === 'reading') sources.get(term).add(sourceId)
    if (entry.detail?.other) sources.get(term).add(entry.detail.other.title)
    const kind = entry.detail?.kind || (!alternative ? '词义' : /\s/.test(from + to) ? '短语替换' : '单词替换')
    return { ...entry, key, occurrence, id, from, to, why: alternative ? gloss : '', kind, sources: sources.get(term) }
  })
}
export function shuffled(items) {
  const result = [...items]
  for (let i = result.length - 1; i > 0; i--) {
    const j = Math.floor(Math.random() * (i + 1))
    ;[result[i], result[j]] = [result[j], result[i]]
  }
  return result
}

export function choices(row, rows, reverse) {
  const [ask, answer] = reverse ? ['to', 'from'] : ['from', 'to']
  const seen = new Set(rows.filter(other => normalize(other[ask]) === normalize(row[ask]))
    .map(other => normalize(other[answer])))
  const result = [row[answer]]
  const candidates = shuffled(rows).sort((a,b) => Number(b.kind === row.kind) - Number(a.kind === row.kind))
  for (const candidate of candidates) {
    const value = normalize(candidate[answer])
    if (!value || seen.has(value) || value === normalize(row[ask])) continue
    seen.add(value)
    result.push(candidate[answer])
    if (result.length === 4) break
  }
  return shuffled(result)
}

export function contextFor(row, lesson, adjacent) {
  const question = lesson.questions.find(q => q.id === row.id)
  const prompt = lesson.groups.flatMap(g => g.prompts).find(p => p.questions.includes(question))
  const matches = line => (' ' + normalize(line) + ' ').includes(' ' + normalize(row.to) + ' ')
  const lines = lesson.passage
  const index = question?.evidence >= 0 && matches(lines[question.evidence])
    ? question.evidence : lines.findIndex(matches)
  const radius = adjacent ? 1 : 0
  const passage = index < 0 ? '' : lines.slice(Math.max(0, index - radius), index + radius + 1).join('\n')
  return { stem: prompt?.stem || '', question, passage }
}

export function bundledContext(row) {
  const { passage, gist, logic } = row.detail
  return { passage, explanation: [gist, logic].filter(Boolean).join(' · ') }
}

export function record(previous = {}, correct, now) {
  const streak = correct ? (previous.streak || 0) + 1 : 0
  const days = [0, 1, 3, 7, 14, 30][Math.min(streak, 5)]
  const date = new Date(now).toDateString()
  return { ...previous, streak, due: now + days * 86400000,
    attempts: (previous.attempts || 0) + 1, hits: (previous.hits || 0) + Number(correct),
    date, today: (previous.date === date ? previous.today : 0) + 1 }
}

export function status(item, now) {
  if (!item?.attempts) return '未学习'
  if (item.due <= now) return '待复习'
  return item.streak >= 3 ? '已掌握' : '学习中'
}
