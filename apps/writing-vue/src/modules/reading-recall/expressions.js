export const normalize = text => text.toLowerCase().replace(/[^a-z0-9\u3400-\u9fff]+/g, ' ').trim()

// Keep bundled resource labels out of filtering and option selection.
const noteKinds = new Map([
  ['词义', 'meaning'], ['短语替换', 'phrase'], ['单词替换', 'word'], ['词性转换', 'word-class'],
  ['句式转换', 'sentence'], ['逻辑转换', 'logic'], ['隐含语义', 'implicit']
])
const noteDifficulty = new Map([['基础', 'basic'], ['进阶', 'advanced'], ['挑战', 'challenge']])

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
    const type = entry.detail?.kind
    const kind = noteKinds.get(type) || type || (!alternative ? 'meaning' : /\s/.test(from + to) ? 'phrase' : 'word')
    const difficulty = noteDifficulty.get(entry.difficulty) ?? entry.difficulty
    return { ...entry, key, occurrence, id, from, to, why: alternative ? gloss : '', kind, difficulty, sources: sources.get(term) }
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

// Index each direction once. All answers for the same normalized prompt are
// valid synonyms, even when a narrower topic/filter selected the question.
export function choicePool(rows, reverse = false) {
  const [ask, answer] = reverse ? ['to', 'from'] : ['from', 'to']
  const valid = new Map()
  const kinds = new Map()
  const all = new Map()
  for (const row of rows) {
    const prompt = normalize(row[ask])
    const value = normalize(row[answer])
    if (!value) continue
    if (!valid.has(prompt)) valid.set(prompt, new Set())
    valid.get(prompt).add(value)
    if (!kinds.has(row.kind)) kinds.set(row.kind, new Map())
    const option = { value, label: row[answer] }
    kinds.get(row.kind).set(value, option)
    all.set(value, option)
  }
  const byKind = new Map()
  for (const [kind, options] of kinds) byKind.set(kind, [...options.values()])
  return { ask, answer, valid, byKind, all: [...all.values()] }
}

// A partial Fisher-Yates shuffle. Only touched slots need storage, and a
// sparse pool eventually exhausts itself without repeating rejected answers.
function draw(options, result, seen, valid) {
  const slots = new Map()
  for (let end = options.length; end && result.length < 4; end--) {
    const index = Math.floor(Math.random() * end)
    const candidate = options[slots.get(index) ?? index]
    slots.set(index, slots.get(end - 1) ?? end - 1)
    if (seen.has(candidate.value) || valid?.has(candidate.value)) continue
    seen.add(candidate.value)
    result.push(candidate.label)
  }
}

export function choices(row, pool) {
  const { ask, answer, valid, byKind, all } = pool
  const prompt = normalize(row[ask])
  const seen = new Set([prompt, normalize(row[answer])])
  const result = [row[answer]]
  const synonyms = valid.get(prompt)
  if (synonyms?.size === all.length) return result
  draw(byKind.get(row.kind) || [], result, seen, synonyms)
  if (result.length < 4) draw(all, result, seen, synonyms)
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
  if (!item?.attempts) return 'new'
  if (item.due <= now) return 'due'
  return item.streak >= 3 ? 'mastered' : 'learning'
}
