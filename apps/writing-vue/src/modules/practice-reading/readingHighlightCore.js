import { t } from '../../i18n/index.js'
/**
 * DOM-free highlight / dictionary helpers.
 * Keep pure so Node tests can lock snapshot shape without a browser.
 */

export function normalizeComparableText(value) {
  return String(value || '').replace(/\s+/g, ' ').trim()
}

export function escapeRegExp(value) {
  return String(value || '').replace(/[.*+?^${}()|[\]\\]/g, '\\$&')
}

export function normalizeHighlightSnapshot(value, options = {}) {
  const normalizeQuestionId = typeof options.normalizeQuestionId === 'function'
    ? options.normalizeQuestionId
    : (raw) => String(raw || '').trim()

  if (!Array.isArray(value)) {
    return []
  }

  return value
    .map((entry) => {
      if (!entry || typeof entry !== 'object') return null
      const text = normalizeComparableText(entry.text || entry.excerpt)
      if (!text) return null
      const scope = String(entry.scope || '').trim().toLowerCase()
      const startOffset = Number(entry.startOffset ?? entry.start)
      const endOffset = Number(entry.endOffset ?? entry.end)
      const annotationId = entry.id ?? entry.annotationId
      return {
        id: annotationId ? String(annotationId) : null,
        scope: /^((passage|questions)(-[1-3])?|listening-[1-4])$/.test(scope) ? scope : 'unknown',
        text,
        kind: entry.kind === 'note' ? 'note' : 'highlight',
        ...(entry.kind !== 'note' && entry.secondary === true ? { secondary: true } : {}),
        questionId: normalizeQuestionId(entry.questionId) || null,
        startOffset: Number.isFinite(startOffset) ? startOffset : null,
        endOffset: Number.isFinite(endOffset) ? endOffset : null,
        before: normalizeComparableText(entry.before),
        after: normalizeComparableText(entry.after),
        occurrence: Number.isFinite(Number(entry.occurrence)) ? Math.max(0, Number(entry.occurrence)) : 0,
        createdAt: entry.createdAt || new Date().toISOString(),
        mismatch: entry.mismatch ? String(entry.mismatch) : null
      }
    })
    .filter(Boolean)
}

export function activeHighlightRoot(scope, part) {
  const scoped = /^(passage|questions)-([1-3])$/.exec(scope)
  if (!scoped) return scope
  return Number(scoped[2]) === part ? scoped[1] : null
}

// Older full tests stored passage-relative offsets with no part number.
// A common phrase alone is insufficient to place it on a different page.
export function matchesLegacyReadingAnchor(record, fullText, start, end) {
  const before = normalizeComparableText(record.before)
  const after = normalizeComparableText(record.after)
  if (before && !normalizeComparableText(fullText.slice(0, start)).endsWith(before)) return false
  if (after && !normalizeComparableText(fullText.slice(end)).startsWith(after)) return false
  return Boolean(before || after) || record.startOffset == null || record.startOffset === start
}

export function findSequentialTextMatch(fullText, needle, cursor = 0) {
  const haystack = String(fullText || '')
  const text = String(needle || '')
  if (!text) return null
  const start = haystack.indexOf(text, Math.max(0, Number(cursor) || 0))
  if (start < 0) return null
  const end = start + text.length
  return { start, end, nextCursor: end }
}

// The host's definition is the display gloss. ECDICT keeps English separately.
function dictionaryFields(entry) {
  const translation = normalizeComparableText(entry.zh || entry.meaning)
  const gloss = normalizeComparableText(entry.definition)
  const english = normalizeComparableText(entry.payload?.english || entry.en)
  const meaning = translation || (english && english === gloss ? '' : gloss)
  const definition = english || (translation && !/\p{Script=Han}/u.test(gloss) ? gloss : '')
  return {
    meaning,
    definition: definition === meaning ? '' : definition,
    example: normalizeComparableText(entry.example || entry.payload?.example)
  }
}

export function formatDictionaryLookupMeaning(result) {
  if (!result || typeof result !== 'object') return ''
  if (Array.isArray(result.parts) && result.parts.length) {
    return result.parts.map(normalizeDictionaryLookupPart).filter(Boolean)
      .map(part => [part.term, part.meaning || part.definition].filter(Boolean).join(': '))
      .join('；')
  }
  const { meaning, definition } = dictionaryFields(result)
  return meaning || definition
}

export function formatDictionaryLookupMeta(result) {
  if (!result || typeof result !== 'object') {
    return ''
  }
  return [
    result.phonetic ? `/${normalizeComparableText(result.phonetic)}/` : '',
    normalizeComparableText(result.pos || result.partOfSpeech),
    normalizeComparableText(result.sourceLabel || (result.source === 'ecdict' ? 'ECDICT' : t('reading.local-dictionary')))
  ].filter(Boolean).join(' · ')
}

export function normalizeDictionaryLookupPart(part) {
  if (!part || typeof part !== 'object') {
    return null
  }
  const term = normalizeComparableText(part.term || part.lemma || part.requested)
  const { meaning, definition, example } = dictionaryFields(part)
  if (!term && !meaning && !definition) {
    return null
  }
  return {
    term: term || t('reading.highlighted-word'),
    meta: formatDictionaryLookupMeta(part),
    meaning,
    definition,
    example
  }
}

export function normalizeDictionaryLookupResult(result, fallbackTerm) {
  if (!result || typeof result !== 'object') {
    return {
      found: false,
      term: normalizeComparableText(fallbackTerm),
      meaning: '',
      definition: '',
      example: '',
      meta: t('reading.local-dictionary'),
      sourceLine: '',
      parts: [],
      phonetic: '',
      partOfSpeech: '',
      sourceLabel: t('reading.local-dictionary'),
      license: ''
    }
  }
  const parts = Array.isArray(result.parts)
    ? result.parts.map(normalizeDictionaryLookupPart).filter(Boolean)
    : []
  const sourceLabel = normalizeComparableText(result.sourceLabel || (result.source === 'ecdict' ? 'ECDICT' : t('reading.local-dictionary')))
  const license = normalizeComparableText(result.license)
  return {
    found: Boolean(result.found),
    term: normalizeComparableText(result.term || result.lemma || result.requested || fallbackTerm),
    ...dictionaryFields(result),
    meta: parts.length ? '' : formatDictionaryLookupMeta({ ...result, sourceLabel }),
    sourceLine: sourceLabel ? [sourceLabel, license].filter(Boolean).join(' · ') : '',
    parts,
    phonetic: normalizeComparableText(result.phonetic),
    partOfSpeech: normalizeComparableText(result.pos || result.partOfSpeech),
    sourceLabel,
    license
  }
}

export default {
  normalizeComparableText,
  escapeRegExp,
  normalizeHighlightSnapshot,
  activeHighlightRoot,
  matchesLegacyReadingAnchor,
  findSequentialTextMatch,
  formatDictionaryLookupMeaning,
  formatDictionaryLookupMeta,
  normalizeDictionaryLookupPart,
  normalizeDictionaryLookupResult
}
