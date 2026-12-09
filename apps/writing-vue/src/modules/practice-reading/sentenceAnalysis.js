import cet4 from '../../../../../assets/wordlists/cet4.json'
import { invokeCommand } from '@/api/tauri-bridge.js'

const basicWords = new Set([
  ...cet4.map(entry => entry.word.toLowerCase()),
  ...('a an the this that these those i me my mine we us our ours you your yours he him his she her hers it its they them their theirs who whom whose which what where when why how and or but nor so if as than because whilst while although though whether of to in on at for from by per with about against into onto off up out over under through between among without within upon before after during until since is am are was were be being been has have had having do does did doing done can could will would shall should may might must not no yes very just also only then there here such some any all each every both either neither more most less least many much one other another same oneself itself himself herself themselves own too even still yet now ever never again get got'.split(' '))
])
const mainRoles = new Set(['subject', 'predicate', 'object', 'complement'])
const clauses = new Set(['relative_clause', 'noun_clause', 'adverbial_clause'])

export function nodeFamily(node) {
  if (clauses.has(node.form)) return 'clause'
  return node.form === 'clause' ? 'main' : 'phrase'
}

export function brackets(node) {
  const main = node.parent == null && mainRoles.has(node.role)
  const clause = clauses.has(node.form)
  return [`${main ? '[' : ''}${clause ? '(' : ''}`, `${clause ? ')' : ''}${main ? ']' : ''}`]
}

export function isMainBranch(node) {
  return mainRoles.has(node.role) || node.role === 'main_clause'
}

const roleLabels = {
  subject: '主语', predicate: '谓语', object: '宾语', complement: '补语',
  main_clause: '主句', attribute: '定语', adverbial: '状语',
  appositive: '同位语', parenthetical: '插入语', conjunction: '连接词', head: '中心词'
}

const tagLabels = {
  modal: '情态', phrasal_verb: '动词短语',
  negation: '否定', inversion: '倒装', ellipsis: '省略',
  passive: '被动', comparison: '比较', emphasis: '强调',
  there_be: '存在句', it_formal: '形式主语或宾语'
}

export const roleLabel = role => roleLabels[role] || role
export const tagLabel = tag => tagLabels[tag] || tag

export function groupNodes(nodes) {
  const children = new Map()
  for (const node of [...nodes].sort((a, b) => a.start - b.start)) {
    const siblings = children.get(node.parent) || []
    siblings.push(node)
    children.set(node.parent, siblings)
  }
  return children
}

export function lookupSentenceAnalysis(examId, selection) {
  return invokeCommand('sentence_analysis_lookup', {
    examId, selectedText: selection.text, passageText: selection.paragraphText
  })
}

export async function sentenceVocabulary(text, lookup) {
  const words = text.toLowerCase().replaceAll('’', "'").match(/[a-z]+(?:[-'][a-z]+)*/g) || []
  const terms = [...new Set(words.map(word => word.replace(/(?:'s|n't|'re|'ve|'ll|'d|'m)$/, '')))]
    .filter(word => word.length > 1 && !basicWords.has(word))
  const entries = new Map()
  for (let offset = 0; offset < terms.length; offset += 12) {
    const batch = await Promise.all(terms.slice(offset, offset + 12).map(async term => {
      const entry = await lookup(term)
      if (!entry?.found) return null
      const lemma = entry.payload?.exchange?.match(/(?:^|\/)0:([^/]+)/)?.[1]?.toLowerCase()
      if (lemma && basicWords.has(lemma)) return null
      const base = lemma && lemma !== entry.normalizedTerm ? await lookup(lemma) : entry
      return base?.found ? base : entry
    }))
    for (const entry of batch) {
      const term = (entry?.normalizedTerm || entry?.term || '').toLowerCase()
      if (!term || basicWords.has(term) || entries.has(term)) continue
      const tags = entry.payload?.tags || []
      const rank = entry.payload?.frq
      const difficulty = tags.some(tag => ['cet4', 'zk', 'gk'].includes(tag)) || (rank > 0 && rank <= 2500)
        ? '基础'
        : tags.some(tag => ['gre', 'toefl'].includes(tag)) || rank > 8000
          ? '进阶'
          : '常见学术'
      entries.set(term, { ...entry, difficulty })
    }
  }
  return [...entries.values()]
}
