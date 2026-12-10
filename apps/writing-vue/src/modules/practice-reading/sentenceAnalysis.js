import { t } from '../../i18n/index.js'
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
  get subject() { return t('reading.subject') }, get predicate() { return t('reading.predicate') }, get object() { return t('reading.object') }, get complement() { return t('reading.complement') },
  get main_clause() { return t('reading.main-clause') }, get attribute() { return t('reading.modifier') }, get adverbial() { return t('reading.adverbial') },
  get appositive() { return t('reading.apposition') }, get parenthetical() { return t('reading.parenthetical') }, get conjunction() { return t('reading.conjunction') }, get head() { return t('reading.head') }
}

const tagLabels = {
  get modal() { return t('reading.modality') }, get phrasal_verb() { return t('reading.phrasal-verb') },
  get negation() { return t('reading.negation') }, get inversion() { return t('reading.inversion') }, get ellipsis() { return t('reading.ellipsis') },
  get passive() { return t('reading.passive') }, get comparison() { return t('reading.comparison') }, get emphasis() { return t('reading.emphasis') },
  get there_be() { return t('reading.existential-clause') }, get it_formal() { return t('reading.dummy-subject-or-object') }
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
        ? t('reading.basic')
        : tags.some(tag => ['gre', 'toefl'].includes(tag)) || rank > 8000
          ? t('reading.advanced')
          : t('reading.common-academic')
      entries.set(term, { ...entry, difficulty })
    }
  }
  return [...entries.values()]
}
