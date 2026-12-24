import { t } from '../../i18n/index.js'
import { reactive, ref, watch } from 'vue'
import { upsertAnnotation, listAnnotations, revalidateAnnotations, deleteAnnotation, lookupDictionary, upsertVocab } from '@/api/enrichment-repository.js'
import type { AnnotationRecord } from '@/api/enrichment-repository.js'
import { newKey } from '@/api/reading-repository.js'
import { isTauriRuntime } from '@/api/tauri-bridge.js'
import { vocabularyTerm } from '@/modules/vocabulary/vocabularyTerm.js'
import { isTextEditingTarget } from '@/utils/context-menu.js'
import { isLanMode } from '@/utils/lan-mode.js'
import { useTabletAnnotation } from './useTabletAnnotation.js'
import {
  findReadingVocabRange,
  removeReadingVocabOccurrence,
  listReadingVocabOccurrences,
  restoreReadingVocabOccurrence,
  saveReadingVocabOccurrence
} from '@/modules/vocabulary/readingVocabOccurrences.js'
import { normalizeQuestionId } from './readingQuestionIds'
import {
  activeHighlightRoot,
  escapeRegExp,
  matchesLegacyReadingAnchor,
  normalizeComparableText,
  normalizeDictionaryLookupResult,
  normalizeHighlightSnapshot as normalizeHighlightSnapshotCore
} from './readingHighlightCore.js'

export interface HighlightRecord {
  id?: string
  scope?: string
  text?: string
  excerpt?: string
  kind?: string
  secondary?: boolean
  questionId?: string | null
  startOffset?: number | null
  endOffset?: number | null
  start?: number | null
  end?: number | null
  before?: string | null
  after?: string | null
  occurrence?: number | null
  createdAt?: string
  noteText?: string | null
  contentFingerprint?: string | null
  mismatch?: unknown
  node?: HTMLElement | null
  [key: string]: unknown
}

interface VocabularySelection {
  scope: string
  quote: string
  context: string
  sourceTitle: string
  startOffset: number
  endOffset: number
  before: string
  after: string
  attemptId: string | null
}

interface VocabularyOccurrence extends VocabularySelection {
  id: string
  itemId: string
  createdAt: string
}

const VOCABULARY_HIGHLIGHT = 'collected-reading-vocabulary'

// Atlas also imports matching exercises as short_answer, single_choice or
// table_completion. Restrict the actual choices, not the whole question group.
const MATCHING_OPTIONS = [
  '.headings-pool', '.headings-list', '.cardpool', '.option-pool',
  '.paragraph-dropzone', '.match-dropzone', '.matching-table thead',
  '.people-list', '.location-list', '.location-options', '.list-of-statements',
  '.matching-question-item .matching-options', '.sentence-ending-options',
  '.sentence-completion-options', '.endings-list',
  ':is([data-group-kind^="matching"], [data-group-kind="heading"]) ' +
    ':is(.options-pool, .drag-item, .draggable-word, .drop-target-summary, .options-list, .radio-options, .matching-options, select, label:has(input:is([type="radio"], [type="checkbox"])))',
  '[data-group-kind="short_answer"] .options-pool'
].join(', ')

function intersectsRestrictedOption(range: Range) {
  const start = range.startContainer
  const root = (start instanceof Element ? start : start.parentElement)?.closest('#left, #question-groups')
  if (!root) return false
  const touches = (node: Element) => range.intersectsNode(node) && Boolean(node.textContent?.trim())
  if (Array.from(root.querySelectorAll(MATCHING_OPTIONS)).some(touches)) return true
  // Some older groups carry only unclassified lists and radio labels. Inspect
  // direct instructions so a mixed passage's other exercises stay selectable.
  for (const group of root.querySelectorAll('.group, .question-group')) {
    if (!touches(group)) continue
    const instructions = Array.from(group.querySelectorAll(':scope > p'))
    if (!instructions.some(p => /\b(?:match each|correct ending|list of headings)\b/i.test(p.textContent || ''))) continue
    const choices = group.querySelectorAll(
      ':scope > ul, :scope > ol, :scope > div:not([class]):has(> ul, > p:first-child > strong:only-child),' +
      ':scope > .group:has(> strong:first-child), .list-box, .radio-options, select, .draggable-word, .drop-target-completion'
    )
    if (Array.from(choices).some(touches)) return true
  }
  return false
}

export type ReadingAnnotationKind = 'highlight' | 'note'

export interface NormalizedHighlight {
  id: string | null
  scope: 'passage' | 'questions' | 'unknown' | `listening-${number}` | `${'passage' | 'questions'}-${number}`
  text: string
  kind: 'note' | 'highlight'
  secondary?: boolean
  questionId: string | null
  startOffset: number | null
  endOffset: number | null
  before: string
  after: string
  occurrence: number
  createdAt: string
  mismatch?: string | null
}

export interface DictionaryEntry {
  term?: string
  meaning?: string
  definition?: string
  example?: string
  phonetic?: string
  partOfSpeech?: string
  [key: string]: unknown
}

export interface ReadingHighlightControllerOptions {
  assetIdSource?: () => string | null | undefined
  reviewModeSource?: () => boolean | undefined
  /** Whether mark edits are written to the attempt. Defaults to "not in review mode". */
  persistsMarks?: () => boolean
  dictionaryLookupEnabled?: () => boolean
  sentenceAnalysisEnabled?: () => boolean
  onSentenceAnalysis?: (selection: SentenceSelection) => void
  getAttemptId?: () => string
  getHighlightScope?: () => string
  getReadingPart?: () => number | null
  ensureAttemptId?: () => string
  onAttemptEnsured?: () => void | Promise<boolean>
  onInteraction?: () => void
  appendReadingNoteQuote?: (quote: string) => void
  /** Right-click shows the selection bar only while this is true (post-submit coach). */
  contextMenuEnabledSource?: () => boolean
  vocabularyActivity?: 'reading' | 'listening'
  vocabularySourceTitle?: () => string | null | undefined
  vocabularyOccurrenceId?: () => string | null | undefined
  /** Tablet only: text where a swipe picks a word to look up instead of marking. */
  lookupRootSource?: () => HTMLElement | null
  onLookupSelection?: (range: Range) => void
}

export interface SentenceSelection {
  text: string
  paragraphText: string
}

function createDictionaryBubbleState() {
  return reactive({
    visible: false,
    term: '',
    meaning: '',
    definition: '',
    example: '',
    meta: '',
    sourceLine: '',
    parts: [] as Array<{ term: string; meta: string; meaning: string; definition: string; example: string }>,
    phonetic: '',
    partOfSpeech: '',
    sourceLabel: '',
    license: '',
    found: false,
    saved: false,
    occurrenceSaved: false,
    occurrenceUndo: false,
    saving: false,
    saveError: '',
    left: 0,
    top: 0
  })
}

function resolveQuestionId(raw: unknown): string {
  return normalizeQuestionId(raw) || String(raw || '').trim()
}

export function useReadingHighlights(options: ReadingHighlightControllerOptions = {}) {
  const selectionToolbarVisible = ref(false)
  const selectionVocabTerm = ref('')
  const canAnalyzeSelection = ref(false)
  // isAbove flips the bar over a bottom-edge selection; the arrow mirrors it.
  const selectionToolbarStyle = reactive({ top: '0px', left: '0px', centerX: 0, isAbove: false })
  // True while the active selection sits inside an existing .hl mark; drives
  // the Remove button on the selection bar (fresh text has nothing to remove).
  const selectionHasMark = ref(false)
  const keepSelectionToolbar = ref(false)
  const highlightSnapshot = ref<NormalizedHighlight[]>([])
  const highlightRestoreWarning = ref('')
  const dictionaryBubble = createDictionaryBubbleState()

  let lastSelectionRange: Range | null = null
  let currentHighlightNode: HTMLElement | null = null
  let highlightPersistGeneration = 0
  let listenersAttached = false
  let dictionaryRequest = 0
  let vocabularyRead = 0
  let locatedVocabularyOccurrence = ''
  let vocabularyRows: VocabularyOccurrence[] = []
  let vocabularyRanges: Array<{ row: VocabularyOccurrence; range: Range }> = []
  let activeVocabularySelection: VocabularySelection | null = null
  let activeVocabularyOccurrence: VocabularyOccurrence | null = null
  let occurrenceUndo: { row: VocabularyOccurrence; token: string } | null = null
  let highlightWrites = Promise.resolve(true)
  let retryHighlightWrite: (() => Promise<boolean>) | null = null
  // IDs are allocated when marking. A null entry is always an explicit remove,
  // including a remove made while the initial insert is still in flight.
  const highlightChanges = new Map<string, HighlightRecord | null>()
  // The one gate for everything the tablet does differently.
  const tablet = isLanMode() ? useTabletAnnotation({
    roots: () => Object.values(getHighlightRoots()),
    accepts: (range: Range) => !intersectsRestrictedOption(range),
    present: (range: Range, mark: HTMLElement | null = markAround(range)) => presentRange(range, mark),
    dismiss: () => {
      closeSelectionToolbar()
      closeDictionaryBubble()
    },
    currentRange: () => lastSelectionRange,
    barVisible: selectionToolbarVisible,
    barStyle: selectionToolbarStyle,
    bubble: dictionaryBubble,
    lookupRoot: options.lookupRootSource,
    onLookup: options.onLookupSelection
  }) : null

  function assetId() {
    return String(options.assetIdSource?.() || '').trim()
  }

  function reviewMode() {
    return Boolean(options.reviewModeSource?.())
  }

  function persistsMarks() {
    return options.persistsMarks?.() ?? !reviewMode()
  }

  function canLookupDictionary() {
    return options.dictionaryLookupEnabled?.() ?? true
  }

  watch(canLookupDictionary, (enabled) => {
    if (!enabled) closeDictionaryBubble()
    Object.values(getHighlightRoots()).forEach(root => {
      root?.querySelectorAll<HTMLElement>('.hl').forEach(setHighlightInteraction)
    })
  }, { flush: 'sync' })

  function attemptId() {
    return String(options.getAttemptId?.() || '').trim()
  }

  function ensureAttempt() {
    if (typeof options.ensureAttemptId === 'function') {
      return String(options.ensureAttemptId() || '').trim()
    }
    return attemptId()
  }

  function trackInteraction() {
    options.onInteraction?.()
  }

  async function persistHighlightToStore(
    targetAssetId: string | null | undefined,
    entry: HighlightRecord | null | undefined,
    targetAttemptId: string | null = null
  ) {
    if (!isTauriRuntime() || !targetAssetId || !targetAttemptId || !entry?.text) return null
    try {
      const { annotation } = await upsertAnnotation({
        id: entry.id || null,
        attemptId: targetAttemptId,
        assetId: targetAssetId,
        scope: entry.scope || 'passage',
        questionId: entry.questionId || null,
        kind: entry.kind || 'highlight',
        noteText: entry.noteText || null,
        anchor: {
          text: entry.text,
          secondary: entry.secondary === true,
          before: entry.before || null,
          after: entry.after || null,
          occurrence: entry.occurrence || 0,
          startOffset: entry.startOffset ?? null,
          endOffset: entry.endOffset ?? null,
          contentFingerprint: entry.contentFingerprint || null
        }
      }) as { annotation?: { id?: string } }
      return annotation
    } catch (err) {
      console.warn('persist highlight failed', err)
      return null
    }
  }

  async function deleteHighlightFromStore(
    id: string | null | undefined,
    targetAssetId: string | null | undefined = assetId(),
    targetAttemptId: string | null = attemptId() || null
  ) {
    if (!isTauriRuntime() || !id || !targetAssetId || !targetAttemptId) return false
    try {
      await deleteAnnotation(id, targetAssetId, targetAttemptId)
      return true
    } catch (err) {
      console.warn('delete highlight failed', err)
      return false
    }
  }

  function normalizeHighlightSnapshot(value: unknown): NormalizedHighlight[] {
    return normalizeHighlightSnapshotCore(value, {
      normalizeQuestionId: resolveQuestionId
    }) as NormalizedHighlight[]
  }

  async function loadPersistedHighlights(
    targetAssetId: string | null | undefined,
    targetAttemptId: string | null = null,
    documentText: string | null = null,
    kinds: ReadingAnnotationKind[] = ['highlight']
  ) {
    // Highlights belong to an attempt. Never turn an absent attempt into an
    // asset-wide query, because that mixes highlights from unrelated attempts.
    if (!isTauriRuntime() || !targetAssetId || !targetAttemptId) return [] as NormalizedHighlight[]
    const scope = options.getHighlightScope?.()
    try {
      const { items } = documentText && !options.getReadingPart?.()
        ? await revalidateAnnotations(targetAssetId, targetAttemptId, 'passage', documentText)
        : await listAnnotations(targetAssetId, targetAttemptId)
      const requestedKinds = new Set<string>(kinds)
      return normalizeHighlightSnapshot(
        (items || []).filter((item) => item.attemptId === targetAttemptId && requestedKinds.has(String(item.kind || ''))
          && (!scope || item.scope === scope)).map((item: AnnotationRecord) => ({
          scope: item.scope,
          text: item.anchor?.text,
          secondary: item.anchor?.secondary,
          kind: item.kind,
          questionId: item.questionId,
          startOffset: item.anchor?.startOffset,
          endOffset: item.anchor?.endOffset,
          before: item.anchor?.before,
          after: item.anchor?.after,
          occurrence: item.anchor?.occurrence,
          createdAt: item.createdAt,
          noteText: item.noteText,
          mismatch: item.mismatch || null,
          id: item.id
        }))
      )
    } catch (err) {
      console.warn('load highlights failed', err)
      return [] as NormalizedHighlight[]
    }
  }

  async function lookupTermInDictionary(term: string) {
    if (!canLookupDictionary() || !isTauriRuntime()) return null
    try {
      const { entry } = await lookupDictionary(term) as { entry?: DictionaryEntry | null }
      return entry || null
    } catch (err) {
      console.warn('dictionary lookup failed', err)
      return null
    }
  }

  async function saveTermToVocab(
    entry: DictionaryEntry | null | undefined,
    targetAssetId: string | null = null,
    targetAttemptId: string | null = null
  ) {
    if (!canLookupDictionary() || !isTauriRuntime() || !entry?.term) return null
    try {
      const { item } = await upsertVocab({
        term: entry.term,
        definition: entry.definition || entry.meaning || null,
        phonetic: entry.phonetic || null,
        partOfSpeech: entry.partOfSpeech || null,
        example: entry.example || null,
        sourceAssetId: targetAssetId,
        sourceAttemptId: targetAttemptId,
        tags: [options.vocabularyActivity || 'reading']
      }) as { item?: { id: string } }
      return item
    } catch (err) {
      console.warn('save vocab failed', err)
      return null
    }
  }

  function getHighlightRoots(): Record<string, HTMLElement | null> {
    if (typeof document === 'undefined') {
      return {}
    }
    const scope = options.getHighlightScope?.()
    if (scope) return { [scope]: document.getElementById('question-groups') }
    return {
      passage: document.getElementById('left'),
      questions: document.getElementById('question-groups')
    }
  }

  function isInsideExplanationNode(node: Node | null | undefined) {
    const element = node?.nodeType === Node.TEXT_NODE
      ? (node as Text).parentElement
      : (node as Element | null | undefined)
    return Boolean(element?.closest?.('.reading-explanation-card, .reading-group-explanation, .reading-question-explanation, .reading-question-explanation-list, [data-study-extra]'))
  }

  function getTextNodes(root: HTMLElement | null | undefined) {
    const nodes: Text[] = []
    if (!root || typeof document === 'undefined') {
      return nodes
    }
    const walker = document.createTreeWalker(root, NodeFilter.SHOW_TEXT, {
      acceptNode(node) {
        if (!node.nodeValue || isInsideExplanationNode(node)) {
          return NodeFilter.FILTER_REJECT
        }
        return NodeFilter.FILTER_ACCEPT
      }
    })
    let node = walker.nextNode()
    while (node) {
      nodes.push(node as Text)
      node = walker.nextNode()
    }
    return nodes
  }

  function getText(root: HTMLElement | null | undefined) {
    return getTextNodes(root).map((node) => node.textContent || '').join('')
  }

  function captureVocabularySelection(range: Range): VocabularySelection | null {
    if (options.vocabularyActivity === 'listening' || !vocabularyTerm(range.toString())) return null
    const [scope, root] = Object.entries(getHighlightRoots())
      .find(([, element]) => element?.contains(range.commonAncestorContainer)) || []
    if (!root || !scope || isInsideExplanationNode(range.commonAncestorContainer)) return null
    const prefix = range.cloneRange()
    prefix.selectNodeContents(root)
    prefix.setEnd(range.startContainer, range.startOffset)
    const nodes = getTextNodes(root)
    let startOffset = 0
    for (const node of nodes) {
      if (node === range.startContainer) {
        startOffset += range.startOffset
        break
      }
      if (!prefix.intersectsNode(node)) break
      startOffset += node.length
    }
    const fullText = nodes.map(node => node.data).join('')
    const quote = range.toString()
    const endOffset = startOffset + quote.length
    if (fullText.slice(startOffset, endOffset) !== quote) return null
    const block = (range.startContainer.parentElement)?.closest('p, li, td')
    return {
      scope, quote, startOffset, endOffset,
      context: normalizeComparableText(block?.textContent || ''),
      sourceTitle: String(options.vocabularySourceTitle?.() || ''),
      before: fullText.slice(Math.max(0, startOffset - 24), startOffset),
      after: fullText.slice(endOffset, endOffset + 24),
      attemptId: attemptId() || null
    }
  }

  function paintVocabularyOccurrences() {
    const roots = getHighlightRoots()
    const ranges = Object.entries(roots).flatMap(([scope, root]) => {
      if (!root) return []
      const text = getText(root)
      return vocabularyRows.filter(row => row.scope === scope).flatMap(row => {
        const offsets = findReadingVocabRange(text, row)
        const range = offsets && resolveRangeFromOffsets(root, offsets[0], offsets[1])
        return range ? [{ row, range }] : []
      })
    })
    vocabularyRanges = ranges
    if (typeof Highlight !== 'undefined') {
      CSS.highlights.set(VOCABULARY_HIGHLIGHT, new Highlight(...ranges.map(item => item.range)))
    }
    const selected = options.vocabularyOccurrenceId?.()
    if (selected && selected !== locatedVocabularyOccurrence) {
      if (locateVocabularyOccurrence(selected)) {
        locatedVocabularyOccurrence = selected
      }
    }
  }

  function locateVocabularyOccurrence(id: string) {
    const range = vocabularyRanges.find(item => item.row.id === id)?.range
    const target = range?.startContainer.parentElement
    if (!target) return false
    target.scrollIntoView({ block: 'center', inline: 'nearest' })
    return true
  }

  async function hydrateVocabularyOccurrences() {
    if (!isTauriRuntime() || options.vocabularyActivity === 'listening') return
    const target = assetId()
    const generation = ++vocabularyRead
    try {
      if (!target) return
      const rows = await listReadingVocabOccurrences('reading', target)
      if (generation !== vocabularyRead || assetId() !== target) return
      vocabularyRows = rows
      paintVocabularyOccurrences()
    } catch (error) {
      console.warn('load vocabulary occurrences failed', error)
    }
  }

  function selectedOccurrence(selection: VocabularySelection | null) {
    if (!selection) return null
    const root = getHighlightRoots()[selection.scope]
    if (!root) return null
    const fullText = getText(root)
    return vocabularyRows.find(row => {
      if (row.scope !== selection.scope || row.quote !== selection.quote) return false
      return findReadingVocabRange(fullText, row)?.[0] === selection.startOffset
    }) || null
  }

  function reportVocabularyOccurrence(rows: VocabularyOccurrence[]) {
    vocabularyRead++
    vocabularyRows = rows
    paintVocabularyOccurrences()
  }

  function unwrapHighlights(root: HTMLElement | null | undefined) {
    if (!root) return
    root.querySelectorAll('.hl, .memorize-locator-highlight').forEach((highlight) => {
      if (isInsideExplanationNode(highlight)) return
      const parent = highlight.parentNode
      if (!parent) return
      while (highlight.firstChild) {
        parent.insertBefore(highlight.firstChild, highlight)
      }
      parent.removeChild(highlight)
      parent.normalize()
    })
  }

  function resolveRangeFromOffsets(root: HTMLElement, start: number, end: number) {
    const nodes = getTextNodes(root)
    let offset = 0
    let startNode: Text | null = null
    let endNode: Text | null = null
    let startOffset = 0
    let endOffset = 0
    nodes.some((node) => {
      const text = node.textContent || ''
      const nextOffset = offset + text.length
      if (!startNode && start >= offset && start < nextOffset) {
        startNode = node
        startOffset = Math.max(0, start - offset)
      }
      if (!endNode && end >= offset && end <= nextOffset) {
        endNode = node
        endOffset = Math.max(0, end - offset)
      }
      offset = nextOffset
      return Boolean(startNode && endNode)
    })
    if (!startNode || !endNode) {
      return null
    }
    const range = document.createRange()
    range.setStart(startNode, startOffset)
    range.setEnd(endNode, endOffset)
    return range
  }

  function applyHighlightKind(node: HTMLElement, kind = 'highlight', secondary = false) {
    node.classList.add('hl')
    node.classList.add('review-dictionary-highlight')
    node.dataset.hlType = kind === 'note' ? 'note' : 'highlight'
    if (secondary && kind !== 'note') node.dataset.hlLevel = 'secondary'
    else delete node.dataset.hlLevel
  }

  function setHighlightInteraction(node: HTMLElement) {
    if (canLookupDictionary()) {
      node.tabIndex = 0
      node.setAttribute('role', 'button')
      node.setAttribute('aria-label', t('reading.view-annotation', { p0: (normalizeComparableText(node.textContent)) }))
    } else {
      for (const attribute of ['tabindex', 'role', 'aria-label']) node.removeAttribute(attribute)
    }
  }

  function quoteMatches(documentText: string, quote: string) {
    const pattern = new RegExp(`(?=(${quote.split(/\s+/).map(escapeRegExp).join('\\s+')}))`, 'gu')
    return documentText.matchAll(pattern)
  }

  function resolveHighlightQuestionId(node: Element | null | undefined) {
    const element = node?.closest?.('[data-answer-question-id], [data-review-question-id], [data-question], [data-question-id], [name]') as HTMLElement | null
    return resolveQuestionId(
      element?.dataset?.answerQuestionId
      || element?.dataset?.reviewQuestionId
      || element?.dataset?.question
      || element?.dataset?.questionId
      || element?.getAttribute?.('name')
    ) || null
  }

  function applyHighlightRecord(root: HTMLElement, record: NormalizedHighlight | HighlightRecord, legacyPart = false) {
    const fullText = getText(root)
    if (!fullText || !record?.text) {
      return false
    }
    const candidates: Array<{ start: number; end: number }> = []
    const start = Number(record.startOffset)
    const end = Number(record.endOffset)
    const quote = normalizeComparableText(record.text)
    if (!quote) return false
    let ordinal = 0
    for (const matched of quoteMatches(fullText, quote)) {
      if (ordinal++ === (Number(record.occurrence) || 0)) {
        candidates.push({ start: matched.index, end: matched.index + matched[1].length })
        break
      }
    }
    if (Number.isFinite(start) && Number.isFinite(end) && end > start) {
      candidates.push({ start, end })
    }
    for (const candidate of candidates) {
      if (legacyPart && !matchesLegacyReadingAnchor(record, fullText, candidate.start, candidate.end)) continue
      const range = resolveRangeFromOffsets(root, candidate.start, candidate.end)
      if (!range || range.collapsed || normalizeComparableText(range.toString()) !== quote) continue
      if (intersectsRestrictedOption(range)) continue
      const span = document.createElement('span')
      applyHighlightKind(span, record.kind === 'note' ? 'note' : 'highlight', record.secondary)
      span.dataset.createdAt = record.createdAt || new Date().toISOString()
      if (record.id) span.dataset.annotationId = String(record.id)
      try {
        range.surroundContents(span)
        setHighlightInteraction(span)
        return true
      } catch (_) {
        // fall through to next candidate
      }
    }
    return false
  }

  async function persistHighlightChanges(
    generation: number,
    currentAssetId: string,
    currentAttemptId: string
  ) {
    for (const [id, entry] of [...highlightChanges]) {
      if (generation !== highlightPersistGeneration) return true
      if (highlightChanges.get(id) !== entry) continue
      const saved = entry
        ? (await persistHighlightToStore(currentAssetId, entry, currentAttemptId))?.id === id
        : await deleteHighlightFromStore(id, currentAssetId, currentAttemptId)
      if (generation !== highlightPersistGeneration) return true
      if (saved && highlightChanges.get(id) === entry) highlightChanges.delete(id)
    }
    return !highlightChanges.size
  }

  function queueHighlightWrite() {
    const generation = highlightPersistGeneration
    const targetAssetId = assetId()
    if (!highlightChanges.size || !isTauriRuntime() || !targetAssetId || !persistsMarks()) return
    if (!attemptId() && !ensureAttempt()) return
    const write = async () => {
      if (generation !== highlightPersistGeneration || assetId() !== targetAssetId) return true
      // A generated id alone does not satisfy the annotation foreign key.
      if ((await options.onAttemptEnsured?.()) === false) return false
      if (generation !== highlightPersistGeneration || assetId() !== targetAssetId) return true
      // Suite drafts may receive their authoritative attempt id during save.
      const targetAttemptId = attemptId()
      if (!targetAttemptId) return false
      return persistHighlightChanges(generation, targetAssetId, targetAttemptId)
    }
    retryHighlightWrite = write
    highlightWrites = highlightWrites.then(write).catch(handleHighlightWriteError)
  }

  function handleHighlightWriteError(error: unknown) {
    console.warn('persist highlight queue failed', error)
    return false
  }

  async function flushHighlightWrites() {
    let pending
    let retried = false
    do {
      pending = highlightWrites
      const saved = await pending
      if (pending !== highlightWrites) continue
      if (saved || retried || !retryHighlightWrite) return saved
      retried = true
      highlightWrites = retryHighlightWrite().catch(handleHighlightWriteError)
    } while (true)
  }

  function snapshotHighlights(changed?: Set<HTMLElement>) {
    // The DOM contains just the mounted part. Submission reads the whole
    // attempt, and only explicit edits need fresh DOM anchors.
    if (!changed?.size) return highlightSnapshot.value
    const roots = getHighlightRoots()
    const part = options.getReadingPart?.()
    const records = new Map<string, HighlightRecord>()
    Object.entries(roots).forEach(([scope, root]) => {
      if (!root) return
      const fragments = getTextNodes(root)
      const fullText = fragments.map(node => node.data).join('')
      const starts = new Map<HTMLElement, number>()
      let offset = 0
      for (const fragment of fragments) {
        const highlight = fragment.parentElement?.closest<HTMLElement>('.hl')
        if (highlight && !starts.has(highlight)) starts.set(highlight, offset)
        offset += fragment.length
      }
      for (const [element, start] of starts) {
        if (!changed.has(element)) continue
        const raw = element.textContent || ''
        const text = normalizeComparableText(raw)
        if (!text) continue
        const hit = start + raw.length - raw.trimStart().length
        const endOffset = start + raw.trimEnd().length
        let occurrence = 0
        for (const match of quoteMatches(fullText, text)) {
          if (match.index >= hit) break
          occurrence++
        }
        const annotationId = element.dataset.annotationId ||= newKey('ann')
        records.set(annotationId, {
          id: annotationId,
          scope: part ? `${scope}-${part}` : scope,
          text,
          kind: element.dataset.hlType === 'note' ? 'note' : 'highlight',
          secondary: element.dataset.hlLevel === 'secondary',
          questionId: resolveHighlightQuestionId(element),
          startOffset: hit,
          endOffset,
          before: fullText.slice(Math.max(0, hit - 20), hit),
          after: fullText.slice(endOffset, endOffset + 20),
          occurrence,
          createdAt: element.dataset.createdAt || new Date().toISOString()
        })
      }
    })
    highlightSnapshot.value = [
      ...highlightSnapshot.value.filter(record => !record.id || !records.has(record.id)),
      ...normalizeHighlightSnapshot([...records.values()])
    ]
    if (persistsMarks()) {
      records.forEach((entry, id) => highlightChanges.set(id, entry))
      queueHighlightWrite()
    }
    if (vocabularyRows.length) paintVocabularyOccurrences()
    return highlightSnapshot.value
  }

  function restoreHighlightsFromRecords(records: unknown[] = []) {
    const roots = getHighlightRoots()
    const part = options.getReadingPart?.()
    Object.values(roots).forEach((root) => unwrapHighlights(root))
    normalizeHighlightSnapshot(records).forEach((record) => {
      const key = activeHighlightRoot(record.scope, part)
      const root = key && roots[key]
      if (root) applyHighlightRecord(root, record, Boolean(part && key === record.scope))
    })
    void hydrateVocabularyOccurrences()
  }

  function closeSelectionToolbar() {
    selectionToolbarVisible.value = false
    selectionHasMark.value = false
    keepSelectionToolbar.value = false
    lastSelectionRange = null
    currentHighlightNode = null
    selectionVocabTerm.value = ''
    canAnalyzeSelection.value = false
  }

  function sentenceRangeText(range: Range) {
    const content = range.cloneContents()
    content.querySelectorAll('p, br').forEach(node => node.after('\n'))
    return (content.textContent || '').trim()
  }

  function isSentenceSelection(range: Range) {
    const passage = getHighlightRoots().passage
    return Boolean(options.onSentenceAnalysis && options.sentenceAnalysisEnabled?.() && reviewMode()
      && passage?.contains(range.commonAncestorContainer)
      && !isInsideExplanationNode(range.startContainer) && !isInsideExplanationNode(range.endContainer)
      && (sentenceRangeText(range).match(/\p{L}+(?:['’\-]\p{L}+)*/gu)?.length || 0) > 3)
  }

  function openSentenceAnalysis(range = lastSelectionRange) {
    if (!range || !isSentenceSelection(range)) return false
    const paragraphs = Array.from(getHighlightRoots().passage?.querySelectorAll<HTMLElement>('.passage-block p') || [])
      .filter(paragraph => !isInsideExplanationNode(paragraph))
    const touched = paragraphs.filter(paragraph => range.intersectsNode(paragraph))
    const text = sentenceRangeText(range)
    const paragraphText = touched.map(paragraph => paragraph.innerText).join('\n\n')
    closeSelectionToolbar()
    closeDictionaryBubble()
    window.getSelection()?.removeAllRanges()
    options.onSentenceAnalysis?.({
      text,
      paragraphText
    })
    return true
  }

  function closeDictionaryBubble() {
    dictionaryRequest++
    dictionaryBubble.visible = false
    dictionaryBubble.term = ''
    dictionaryBubble.meaning = ''
    dictionaryBubble.definition = ''
    dictionaryBubble.example = ''
    dictionaryBubble.meta = ''
    dictionaryBubble.sourceLine = ''
    dictionaryBubble.parts = []
    dictionaryBubble.phonetic = ''
    dictionaryBubble.partOfSpeech = ''
    dictionaryBubble.sourceLabel = ''
    dictionaryBubble.license = ''
    dictionaryBubble.found = false
    dictionaryBubble.saved = false
    dictionaryBubble.occurrenceSaved = false
    dictionaryBubble.occurrenceUndo = false
    dictionaryBubble.saving = false
    dictionaryBubble.saveError = ''
    activeVocabularySelection = null
    activeVocabularyOccurrence = null
    occurrenceUndo = null
    currentHighlightNode = null
  }

  // Anchor below the selection: the ::before arrow points up at the word and a
  // 53px bar above (offset 44) would cover the top of the selected text.
  // Near the viewport bottom the bar (53px buttons + 2px borders + 6px arrow)
  // would clip, so flip it above the selection instead.
  const SELECTION_TOOLBAR_HEIGHT = 61
  function positionSelectionToolbar(rect: Pick<DOMRect, 'top' | 'bottom' | 'left' | 'width'>) {
    // #selbar is position: fixed, so everything here is viewport coordinates.
    // The bar width varies with its button set; UnifiedSelectionBar measures it
    // and derives left + arrow offset from centerX.
    const centerX = rect.left + (rect.width / 2)
    const flipAbove = rect.bottom + SELECTION_TOOLBAR_HEIGHT + 8 > window.innerHeight
      && rect.top - SELECTION_TOOLBAR_HEIGHT - 8 >= 0
    selectionToolbarStyle.isAbove = flipAbove
    selectionToolbarStyle.top = `${Math.max(8, Math.round(flipAbove
      ? rect.top - SELECTION_TOOLBAR_HEIGHT - 8
      : rect.bottom + 8))}px`
    selectionToolbarStyle.centerX = centerX
    selectionToolbarStyle.left = `${Math.max(8, Math.round(centerX - 110))}px`
    selectionToolbarVisible.value = true
  }

  function markAround(range: Range) {
    const node = range.commonAncestorContainer
    const element = node.nodeType === Node.TEXT_NODE ? node.parentElement : node as Element
    return element?.closest?.('.hl') as HTMLElement | null
  }

  function presentRange(
    range: Range,
    mark: HTMLElement | null,
    anchor: Pick<DOMRect, 'top' | 'bottom' | 'left' | 'width'> | null = null
  ) {
    lastSelectionRange = range.cloneRange()
    canAnalyzeSelection.value = isSentenceSelection(range)
    selectionVocabTerm.value = vocabularyTerm(range.toString())
    currentHighlightNode = mark
    selectionHasMark.value = Boolean(mark || marksInSelection(range).length)
    if (!anchor && tablet?.placeBar(range)) return
    positionSelectionToolbar(anchor || range.getBoundingClientRect())
  }

  // Dragging touch selection handles fires selectionchange continuously; wait for the
  // handles to settle instead of re-positioning the bar on every step.
  const COARSE_SETTLE_MS = 250
  let selectionTimer: number | undefined
  const isCoarsePointer = () => window.matchMedia?.('(pointer: coarse)').matches === true

  function handleSelectionChange() {
    const coarse = isCoarsePointer()
    if (coarse) window.clearTimeout(selectionTimer)
    selectionTimer = window.setTimeout(() => {
      if (keepSelectionToolbar.value) return
      const selection = window.getSelection?.()
      if (tablet?.keepsPreview(selection)) return
      if (!selection || !selection.rangeCount || selection.isCollapsed) {
        selectionVocabTerm.value = ''
        canAnalyzeSelection.value = false
        if (!currentHighlightNode) {
          selectionToolbarVisible.value = false
        }
        return
      }
      const range = selection.getRangeAt(0)
      const container = range.commonAncestorContainer.nodeType === Node.TEXT_NODE
        ? range.commonAncestorContainer.parentElement
        : range.commonAncestorContainer as Element | null
      const roots = Object.values(getHighlightRoots()).filter(Boolean) as HTMLElement[]
      const insideRoot = roots.some((root) => root.contains(container))
      const highlightNode = container?.closest?.('.hl') as HTMLElement | null
      if ((!insideRoot && !highlightNode) || intersectsRestrictedOption(range)) {
        closeSelectionToolbar()
        return
      }
      presentRange(range, highlightNode)
    }, coarse ? COARSE_SETTLE_MS : 10)
  }

  // Right-click on a passage/question selection opens the toolbar at the pointer.
  function handleSelectionContextMenu(event: MouseEvent) {
    // A tablet long press belongs to the system selection, not to the pointer menu.
    if (tablet && (event as PointerEvent).pointerType === 'touch') return
    if (!options.contextMenuEnabledSource?.() || isTextEditingTarget(event.target)) return
    const selection = window.getSelection?.()
    if (!selection || !selection.rangeCount || selection.isCollapsed || !selection.toString().trim()) return
    const range = selection.getRangeAt(0)
    const ancestor = range.commonAncestorContainer
    const container = ancestor.nodeType === Node.TEXT_NODE ? ancestor.parentElement : ancestor as Element | null
    const roots = Object.values(getHighlightRoots()).filter(Boolean) as HTMLElement[]
    if (!roots.some((root) => root.contains(container))) return
    if (intersectsRestrictedOption(range)) return closeSelectionToolbar()
    event.preventDefault()
    presentRange(range, container?.closest?.('.hl') as HTMLElement | null,
      { top: event.clientY, bottom: event.clientY, left: event.clientX, width: 0 })
  }

  function marksInSelection(range: Range) {
    const root = Object.values(getHighlightRoots()).find(element => element?.contains(range.commonAncestorContainer))
    return Array.from(root?.querySelectorAll<HTMLElement>('.hl') || [])
      .filter(node => !isInsideExplanationNode(node) && range.intersectsNode(node))
  }

  function applySelectionHighlight(kind = 'highlight') {
    const selection = lastSelectionRange
    if (!selection || selection.collapsed || intersectsRestrictedOption(selection)) return false
    const root = Object.values(getHighlightRoots()).find(element => element?.contains(selection.commonAncestorContainer))
    if (!root) return false
    const slices = getTextNodes(root).flatMap(node => {
      if (!selection.intersectsNode(node)) return []
      const mark = node.parentElement?.closest<HTMLElement>('.hl')
      if (mark?.dataset.hlType === 'note' || (kind !== 'note' && mark?.dataset.hlLevel === 'secondary')) return []
      const start = selection.startContainer === node ? selection.startOffset : 0
      const end = selection.endContainer === node ? selection.endOffset : node.length
      return node.data.slice(start, end).trim() ? [{ node, start, end, mark }] : []
    })
    const createdAt = new Date().toISOString()
    const changed = new Set<HTMLElement>()
    for (const { node, start, end, mark } of slices) {
      if (mark) {
        // Keep one annotation per run. A second pass over only part of the
        // original mark must leave its neighbours brown, without nested spans.
        const copy = (text: string) => {
          const part = mark.cloneNode(false) as HTMLElement
          delete part.dataset.annotationId
          part.textContent = text
          setHighlightInteraction(part)
          changed.add(part)
          return part
        }
        if (start > 0) mark.before(copy(node.data.slice(0, start)))
        if (end < node.length) mark.after(copy(node.data.slice(end)))
        node.data = node.data.slice(start, end)
        applyHighlightKind(mark, kind, true)
        setHighlightInteraction(mark)
        changed.add(mark)
        continue
      }
      const fragment = document.createRange()
      fragment.setStart(node, start)
      fragment.setEnd(node, end)
      const span = document.createElement('span')
      applyHighlightKind(span, kind)
      span.dataset.createdAt = createdAt
      fragment.surroundContents(span)
      setHighlightInteraction(span)
      changed.add(span)
    }
    window.getSelection?.()?.removeAllRanges()
    if (slices.length) {
      snapshotHighlights(changed)
      trackInteraction()
    }
    closeSelectionToolbar()
    return slices.length > 0
  }

  function applySelectionNote() {
    const selectedText = normalizeComparableText(lastSelectionRange?.toString?.())
    if (applySelectionHighlight('note') && selectedText) {
      options.appendReadingNoteQuote?.(selectedText)
    }
  }

  function removeSelectionHighlight() {
    const targets = currentHighlightNode ? [currentHighlightNode] : lastSelectionRange ? marksInSelection(lastSelectionRange) : []
    const removed = new Set<string>()
    for (const target of targets) {
      const parent = target.parentNode
      if (!parent) continue
      const annotationId = target.dataset?.annotationId
        ? String(target.dataset.annotationId)
        : null
      while (target.firstChild) {
        parent.insertBefore(target.firstChild, target)
      }
      parent.removeChild(target)
      parent.normalize()
      if (annotationId) removed.add(annotationId)
    }
    if (targets.length) {
      highlightSnapshot.value = highlightSnapshot.value.filter(entry => !entry.id || !removed.has(entry.id))
      if (persistsMarks()) {
        removed.forEach(id => highlightChanges.set(id, null))
        queueHighlightWrite()
      }
      if (vocabularyRows.length) paintVocabularyOccurrences()
      trackInteraction()
    }
    window.getSelection?.()?.removeAllRanges()
    closeSelectionToolbar()
  }

  function lookupSelectionWord() {
    if (!canLookupDictionary()) return
    const term = vocabularyTerm(lastSelectionRange?.toString())
    if (!term || !lastSelectionRange) return
    const rect = lastSelectionRange.getBoundingClientRect()
    const selection = captureVocabularySelection(lastSelectionRange)
    closeSelectionToolbar()
    void lookupVocabularyAt(term, rect, selection)
  }

  function openDictionaryBubble(highlight: HTMLElement | null | undefined) {
    const term = normalizeComparableText(highlight?.textContent)
    if (!term || !highlight) return
    currentHighlightNode = highlight
    const range = document.createRange()
    range.selectNodeContents(highlight)
    return lookupVocabularyAt(term, highlight.getBoundingClientRect(), captureVocabularySelection(range))
  }

  async function lookupVocabularyAt(
    term: string,
    rect: Pick<DOMRect, 'left' | 'bottom'>,
    selection: VocabularySelection | null = null,
    occurrence: VocabularyOccurrence | null = selectedOccurrence(selection)
  ) {
    if (!canLookupDictionary()) return
    const request = ++dictionaryRequest
    activeVocabularySelection = selection
    activeVocabularyOccurrence = occurrence
    occurrenceUndo = null
    dictionaryBubble.occurrenceSaved = Boolean(occurrence)
    dictionaryBubble.occurrenceUndo = false
    dictionaryBubble.saving = false
    dictionaryBubble.saveError = ''
    dictionaryBubble.term = term
    dictionaryBubble.meaning = t('reading.loading-the-local-dictionary')
    dictionaryBubble.definition = ''
    dictionaryBubble.example = ''
    dictionaryBubble.meta = t('reading.local-dictionary')
    dictionaryBubble.sourceLine = ''
    dictionaryBubble.parts = []
    dictionaryBubble.phonetic = ''
    dictionaryBubble.partOfSpeech = ''
    dictionaryBubble.sourceLabel = ''
    dictionaryBubble.license = ''
    dictionaryBubble.found = false
    dictionaryBubble.saved = Boolean(occurrence)
    dictionaryBubble.left = Math.max(12, Math.round(Math.min(rect.left, window.innerWidth - 360)))
    // When the selection bar is open over the same anchor (selection ending in
    // an existing highlight), drop the bubble below the bar instead of stacking
    // the higher-z bubble over its lower half. Both are position:fixed, so the
    // viewport rects are directly comparable.
    let bubbleTop = rect.bottom + 8
    const selbar = document.getElementById('selbar')
    if (selbar?.classList.contains('is-open')) {
      const selbarRect = selbar.getBoundingClientRect()
      if (selbarRect.height > 0) {
        bubbleTop = Math.max(bubbleTop, selbarRect.bottom + 8)
      }
    }
    dictionaryBubble.top = Math.max(12, Math.round(bubbleTop))
    dictionaryBubble.visible = true
    const lookup = await lookupTermInDictionary(term)
    if (request !== dictionaryRequest) return
    applyDictionaryLookupToBubble(lookup, term)
  }

  function applyDictionaryLookupToBubble(lookup: DictionaryEntry | null | undefined, fallbackTerm: string) {
    const normalized = normalizeDictionaryLookupResult(lookup, fallbackTerm)
    dictionaryBubble.term = normalized.term || normalizeComparableText(fallbackTerm)
    dictionaryBubble.meaning = normalized.meaning
    dictionaryBubble.definition = normalized.parts.length ? '' : normalized.definition
    dictionaryBubble.example = normalized.example
    dictionaryBubble.meta = normalized.meta || (normalized.found ? normalized.sourceLabel : t('reading.local-dictionary'))
    dictionaryBubble.sourceLine = normalized.sourceLine
    dictionaryBubble.parts = normalized.parts
    dictionaryBubble.phonetic = normalized.phonetic
    dictionaryBubble.partOfSpeech = normalized.partOfSpeech
    dictionaryBubble.sourceLabel = normalized.sourceLabel
    dictionaryBubble.license = normalized.license
    dictionaryBubble.found = normalized.found
  }

  async function saveDictionaryBubbleWord() {
    const word = normalizeComparableText(dictionaryBubble.term)
    if (!canLookupDictionary() || !word || dictionaryBubble.saving) return
    const request = dictionaryRequest
    const target = assetId()
    const sourceAttempt = attemptId() || null
    const selection = activeVocabularySelection
    dictionaryBubble.saving = true
    dictionaryBubble.saveError = ''

    try {
      if (activeVocabularyOccurrence) {
        const row = activeVocabularyOccurrence
        const { rows, token } = await removeReadingVocabOccurrence('reading', target, row)
        if (assetId() === target) reportVocabularyOccurrence(rows)
        if (request === dictionaryRequest) {
          occurrenceUndo = { row, token }
          activeVocabularyOccurrence = null
        }
      } else if (occurrenceUndo) {
        const { row, token } = occurrenceUndo
        const rows = await restoreReadingVocabOccurrence('reading', target, row, token)
        if (assetId() === target) reportVocabularyOccurrence(rows)
        if (request === dictionaryRequest) {
          activeVocabularyOccurrence = row
          occurrenceUndo = null
        }
      } else {
        // On a miss let the backend look up a real definition or leave it empty.
        const definition = dictionaryBubble.found ? (dictionaryBubble.meaning || dictionaryBubble.definition || '') : ''
        const item = await saveTermToVocab({
          term: word, definition,
          example: dictionaryBubble.example || '',
          phonetic: dictionaryBubble.phonetic || undefined,
          partOfSpeech: dictionaryBubble.partOfSpeech || undefined
        }, target || null, sourceAttempt)
        if (!item) throw new Error('Vocabulary save failed')
        if (selection && target) {
          const rows = await saveReadingVocabOccurrence('reading', target, selection, item.id)
          if (assetId() === target) reportVocabularyOccurrence(rows)
          if (request === dictionaryRequest) activeVocabularyOccurrence = selectedOccurrence(selection)
        }
        if (request === dictionaryRequest) dictionaryBubble.saved = true
      }
      if (request === dictionaryRequest) {
        dictionaryBubble.occurrenceSaved = Boolean(activeVocabularyOccurrence)
        dictionaryBubble.occurrenceUndo = Boolean(occurrenceUndo)
      }
    } catch {
      if (request === dictionaryRequest) dictionaryBubble.saveError = t('reading.could-not-update-this-vocabulary-entry')
    } finally {
      if (request === dictionaryRequest) dictionaryBubble.saving = false
    }
  }

  function handleDocumentClick(event: Event) {
    const target = event.target as Element | null
    if (canLookupDictionary() && event instanceof MouseEvent && Object.values(getHighlightRoots()).some(root => root?.contains(target))) {
      // Do not open a saved anchor while the learner is selecting a new range.
      if (window.getSelection()?.isCollapsed !== false) {
        const saved = vocabularyRanges.find(({ range }) => Array.from(range.getClientRects()).some(rect =>
          event.clientX >= rect.left && event.clientX <= rect.right &&
          event.clientY >= rect.top && event.clientY <= rect.bottom
        ))
        if (saved) {
          void lookupVocabularyAt(saved.row.quote, saved.range.getBoundingClientRect(), saved.row, saved.row)
          return
        }
      }
    }
    const highlight = target?.closest?.('.hl') as HTMLElement | null
    if (highlight && Object.values(getHighlightRoots()).some((root) => root?.contains(highlight))) {
      if (window.getSelection()?.isCollapsed === false) return
      const range = document.createRange()
      range.selectNodeContents(highlight)
      if (openSentenceAnalysis(range)) return
      if (canLookupDictionary()) {
        void openDictionaryBubble(highlight)
        return
      }
      if (tablet?.openMark(highlight, target!)) return
    }
    if (target?.closest?.('#selbar, #review-highlight-dictionary-bubble, #settings-panel, #settings-btn')) {
      return
    }
    if (!keepSelectionToolbar.value) {
      // A drag-selection ends with a click on the selected element; that click
      // races the selectionchange timeout that opens the toolbar. While a
      // non-collapsed selection exists the toolbar must stay up.
      const selection = window.getSelection?.()
      if (selection && selection.rangeCount && !selection.isCollapsed) {
        return
      }
      selectionToolbarVisible.value = false
    }
    closeDictionaryBubble()
  }

  function attachHighlightDocumentListeners() {
    if (listenersAttached || typeof document === 'undefined') return
    document.addEventListener('selectionchange', handleSelectionChange)
    document.addEventListener('click', handleDocumentClick, true)
    document.addEventListener('contextmenu', handleSelectionContextMenu, true)
    document.addEventListener('keydown', handleHighlightKeydown, true)
    listenersAttached = true
    tablet?.setMarking(true)
  }

  function detachHighlightDocumentListeners() {
    if (!listenersAttached || typeof document === 'undefined') return
    document.removeEventListener('selectionchange', handleSelectionChange)
    window.clearTimeout(selectionTimer)
    document.removeEventListener('click', handleDocumentClick, true)
    document.removeEventListener('contextmenu', handleSelectionContextMenu, true)
    document.removeEventListener('keydown', handleHighlightKeydown, true)
    listenersAttached = false
    tablet?.setMarking(false)
    clearVocabularyHighlights()
  }

  function handleHighlightKeydown(event: KeyboardEvent) {
    if (!canLookupDictionary() || (event.key !== 'Enter' && event.key !== ' ')) return
    const target = event.target
    if (!(target instanceof HTMLElement) || !target.matches('.hl[role="button"]')) return
    if (!Object.values(getHighlightRoots()).some(root => root?.contains(target))) return
    event.preventDefault()
    target.click()
  }

  function clearVocabularyHighlights() {
    vocabularyRead++
    vocabularyRows = []
    vocabularyRanges = []
    locatedVocabularyOccurrence = ''
    if (typeof Highlight !== 'undefined') CSS.highlights.delete(VOCABULARY_HIGHLIGHT)
  }

  function bumpHighlightPersistGeneration() {
    highlightPersistGeneration += 1
  }

  function resetHighlightUiState() {
    highlightSnapshot.value = []
    highlightRestoreWarning.value = ''
    highlightWrites = Promise.resolve(true)
    retryHighlightWrite = null
    highlightChanges.clear()
    clearVocabularyHighlights()
    bumpHighlightPersistGeneration()
    closeSelectionToolbar()
    closeDictionaryBubble()
  }

  async function hydrateHighlightsFromStore(
    targetAssetId: string | null | undefined,
    targetAttemptId: string | null = null,
    documentText: string | null = null,
    kinds: ReadingAnnotationKind[] = ['highlight']
  ) {
    if (!isTauriRuntime() || !targetAssetId) {
      highlightRestoreWarning.value = ''
      return [] as NormalizedHighlight[]
    }
    const generation = highlightPersistGeneration
    const loaded = await loadPersistedHighlights(targetAssetId, targetAttemptId, documentText || null, kinds)
    if (generation !== highlightPersistGeneration || assetId() !== targetAssetId) return highlightSnapshot.value
    const valid = loaded.filter((entry) => !entry.mismatch)
    const mismatchCount = loaded.length - valid.length
    highlightRestoreWarning.value = mismatchCount
      ? t('reading.could-not-restore-highlights-because-the', { p0: (mismatchCount) })
      : ''
    if (valid.length || loaded.length) {
      highlightSnapshot.value = valid
    }
    return highlightSnapshot.value
  }

  return {
    canAnalyzeSelection,
    openSentenceAnalysis,
    selectionToolbarVisible,
    selectionVocabTerm,
    selectionToolbarStyle,
    selectionHasMark,
    keepSelectionToolbar,
    highlightSnapshot,
    highlightRestoreWarning,
    dictionaryBubble,
    persistHighlightToStore,
    deleteHighlightFromStore,
    loadPersistedHighlights,
    lookupTermInDictionary,
    lookupSelectionWord,
    lookupVocabularyAt,
    saveTermToVocab,
    normalizeHighlightSnapshot,
    closeSelectionToolbar,
    closeDictionaryBubble,
    resetHighlightUiState,
    snapshotHighlights,
    flushHighlightWrites,
    restoreHighlightsFromRecords,
    applySelectionHighlight,
    applySelectionNote,
    removeSelectionHighlight,
    saveDictionaryBubbleWord,
    attachHighlightDocumentListeners,
    detachHighlightDocumentListeners,
    bumpHighlightPersistGeneration,
    hydrateHighlightsFromStore,
    hydrateVocabularyOccurrences,
    locateVocabularyOccurrence,
    unwrapHighlights,
    getHighlightRoots,
    getTextNodes
  }
}
