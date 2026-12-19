import { computed, onBeforeUnmount, ref, watch } from 'vue'
import { t, formatUiError } from '../../i18n/index.js'
import { idictation } from '@/api/idictation.js'
import { listSettings, upsertSetting } from '@/api/settings-repository.js'
import { deleteVocab, upsertVocab } from '@/api/enrichment-repository.js'
import { listBooks, listVocabularyMetadata, listBookUnits, listBookMemberIds, loadWordbookAnswerSummary, mergeVocabularyWordList, removeCapturedVocabItems, restoreVocabularyProgress } from '@/api/vocabulary-books.js'
import { downloadTextFile } from '@/modules/history/export.js'
import { APP_SLUG } from '@/config/branding.js'
import { readPreferenceSnapshot, reloadTauriPreferences, useTauriPreferences } from '@/composables/useTauriPreferences.js'
import { accumulatedSpellingCount } from './listeningSpelling.js'
import { buildShareableWordList, buildVocabularyProgress, readVocabularyImport, parseVocabularyFile, parseVocabularyProgress, stageVocabularyImport, vocabularyKey } from './vocabFileIO.js'
import { readVocabNotes, saveVocabNote, vocabNoteFor, VOCAB_NOTES_KEY } from './vocabNotes.js'
import { vocabStudyPlanForList } from './vocabStudyPlan.js'
import { changeDictationFavorite, dictationListTitle, DICTATION_FAVORITES_ID } from './vocabDictationCore.js'
import {
  VOCAB_CUSTOM_LISTS_KEY, VOCAB_STUDY_LISTS, VOCAB_STUDY_PLAN_KEY, bookStudyListId, bookVocabulary,
  builtInVocabulary, dataListId, decodeBookStudyListId, loadCoreVocabularyIndex, loadCustomVocabLists,
  loadPersonalVocabulary, namedVocabulary, orderCoreVocabulary, orderRestoredVocabulary,
  scopedVocabularyMetadata, spellingEvidenceForList, studyListCounts, updateCustomVocabLists,
  viewScopeOf, withListContent, studyWordStatus
} from './vocabStudyLists.js'
import { lanBlocksProvider, lanHides } from '@/utils/lan-mode.js'
import { WORD_SORTERS, matchesBin, sortVocabRows, vocabStatus } from './vocabListView.js'

const PAGE_SIZE = 40
const DEFAULT_SCOPE = 'all'

function formatVocabularyWriteError(error, fallback) {
  if (error?.kind === 'temporary' && error.retryable) {
    return t('vocabulary.could-not-save-try-again-later')
  }
  // Only the old, unclassified errors use the operation's generic retry copy.
  if (['invalid_input', 'conflict', 'outcome_unknown'].includes(error?.kind)) {
    return formatUiError(error)
  }
  return formatUiError(error, fallback)
}

/**
 * Everything the word list page and the import/export panel share: the
 * loaded vocabulary, the current scope and filters, and every operation on
 * words and word lists. Views own only their own layout and dialogs.
 */
export function useVocabularyLibrary({
  initialListId = DEFAULT_SCOPE, initialInventory, initialPreferences, masteryCount = 4,
  rememberKey = '', onChanged = () => {}, onRestored = () => {}
} = {}) {
  const preferences = useTauriPreferences([])
  const allItems = ref([])
  const coreOrder = ref(new Map())
  const namedLists = ref([])
  const bookItems = ref([])
  const books = ref([])
  const units = ref([])
  const scope = ref(DEFAULT_SCOPE)
  const unitId = ref('')
  const keyword = ref('')
  const bin = ref('')
  const page = ref(0)
  const importance = ref('all')
  const risk = ref('')
  const minimumMisses = ref(1)
  const sortBy = ref('')
  const topic = ref('')
  const practiceScope = ref('filtered')
  const shuffle = ref(false)
  const mapView = ref(false)
  const picking = ref(false)
  const picked = ref(new Set())
  const copyTo = ref('')
  const copyTitle = ref('')
  const dictationMisses = ref(new Map())
  const now = ref(Date.now())
  const notes = ref({})
  const listContent = ref([])
  const restoredOrder = ref([])
  const spellingEvidence = ref(new Map())
  const progressMetadata = ref([])
  const plan = ref({})
  const loading = ref(true)
  const loadError = ref('')
  const actionError = ref('')
  const notice = ref('')
  const mutating = ref('')
  const listName = ref('')
  const manualTerm = ref('')
  const manualMeaning = ref('')
  const pastedWords = ref('')
  const importDialog = ref(null)
  const pendingImport = ref(null)
  const importError = ref('')
  const editDialog = ref(null)
  const wordEdit = ref(null)
  const editError = ref('')
  const progressDialog = ref(null)
  const pendingProgress = ref(null)
  const removeDialog = ref(null)
  const removing = ref(null)
  let loadGeneration = 0
  let mounted = true
  onBeforeUnmount(() => { mounted = false; loadGeneration++ })

  applyListId(initialListId)
  function applyListId(listId) {
    const book = decodeBookStudyListId(listId)
    scope.value = book ? `book:${book.bookId}` : listId || DEFAULT_SCOPE
    unitId.value = book?.unitId || ''
  }

  const bookId = computed(() => scope.value.startsWith('book:') ? scope.value.slice(5) : '')
  const selectedBook = computed(() => books.value.find(book => book.id === bookId.value))
  const unitTitle = computed(() => units.value.find(unit => unit.id === unitId.value)?.title || '')
  const studyListId = computed(() => bookId.value ? bookStudyListId(bookId.value, unitId.value) : scope.value)
  // Notes, edits and imported metadata live under the list a quick filter is based on.
  const dataId = computed(() => dataListId(studyListId.value))
  const viewScope = computed(() => viewScopeOf(scope.value))
  const builtInList = computed(() => VOCAB_STUDY_LISTS.find(entry => entry.id === scope.value))
  const dataList = computed(() => VOCAB_STUDY_LISTS.find(entry => entry.id === dataId.value))
  const namedList = computed(() => namedLists.value.find(list => list.id === scope.value))
  const dictationFavorites = computed(() => new Set(namedLists.value.find(list => list.id === DICTATION_FAVORITES_ID)?.members))
  const canEditScope = computed(() => Boolean(namedList.value || dataList.value?.editable))
  const canDelete = computed(() => canEditScope.value || dataId.value === 'all')
  const canEditWordDetails = computed(() => Boolean(dataList.value?.tag || namedList.value))
  const canPickImport = computed(() => !mutating.value && !loading.value && !loadError.value)
  const masteryTarget = computed(() => vocabStudyPlanForList({ ...plan.value, masteryCount }, studyListId.value).masteryCount)
  const scopeTitle = computed(() => unitTitle.value || selectedBook.value?.title || viewScope.value?.title
    || dictationListTitle(namedList.value) || builtInList.value?.title || t('vocabulary.all-saved-words'))
  const listCounts = computed(() => studyListCounts(allItems.value, namedLists.value))
  // True while the learner is in the middle of something a background reload must not disturb.
  const busy = computed(() => Boolean(mutating.value || loading.value || wordEdit.value || removing.value
    || pendingImport.value || pendingProgress.value || picked.value.size
    || listName.value || manualTerm.value || manualMeaning.value || pastedWords.value || copyTitle.value))

  const listItems = computed(() => {
    if (bookId.value) return bookItems.value
    if (scope.value === 'all') return allItems.value
    if (viewScope.value) return allItems.value.filter(viewScope.value.match)
    if (namedList.value) return namedVocabulary(namedList.value, allItems.value)
    return builtInList.value ? builtInVocabulary(builtInList.value, allItems.value) : []
  })
  const scopedItems = computed(() => {
    const listId = studyListId.value
    const items = listId === 'default' ? orderCoreVocabulary(listItems.value, coreOrder.value) : listItems.value
    return orderRestoredVocabulary(withListContent(items, listId, listContent.value, notes.value), restoredOrder.value, listId)
  })
  const scopedReviews = computed(() => scopedItems.value.map(item => item.review ?? null))
  const scopedMetadata = computed(() => scopedVocabularyMetadata(progressMetadata.value, studyListId.value))
  const topics = computed(() => [...new Set(scopedItems.value.map(item => item.topic).filter(Boolean))].sort())

  function bookImportance(item) {
    if (Number.isInteger(item.importance) && item.importance >= 0 && item.importance <= 3) return item.importance
    return Math.min(3, Math.floor((item.freq || 0) * 4))
  }

  function seedImportance(item) {
    const frequency = item.freq ?? coreOrder.value.get(vocabularyKey(item.term))?.freq
    return Number.isFinite(frequency) ? bookImportance({ freq: frequency }) : undefined
  }

  function practiceMisses(item) {
    return dictationMisses.value.get(item.id) ?? 0
  }

  /** Listening-spelling mistakes plus failed dictation answers. */
  function misspellings(item) {
    const evidence = spellingEvidence.value.get(item.id)?.count
    return accumulatedSpellingCount(evidence, scopedMetadata.value.get(item.id)?.errorCount) + practiceMisses(item)
  }

  function matchesRisk(item) {
    if (risk.value === 'mistakes') return practiceMisses(item) >= Math.max(1, minimumMisses.value)
    return !risk.value || item[risk.value]
  }

  function wordSource(item) {
    const metadata = scopedMetadata.value.get(item.id)
    return metadata?.sourceAssetId || metadata?.source || item.sourceAssetId
  }

  const sorters = {
    ...WORD_SORTERS,
    importance: (left, right) => bookImportance(right) - bookImportance(left),
    mistakes: (left, right) => practiceMisses(right) - practiceMisses(left)
  }

  const rows = computed(() => {
    const ordered = scope.value === 'all' || bookId.value
      ? sortVocabRows(scopedItems.value, now.value)
      : scopedItems.value
    const filtered = ordered.filter(item => (importance.value === 'all' || bookImportance(item) === importance.value)
      && (!topic.value || item.topic === topic.value)
      && matchesRisk(item)
      && matchesBin(item, bin.value, now.value))
    const query = keyword.value.trim().toLowerCase()
    const matches = query ? filtered.filter(item =>
      [item.term, item.definition, item.example, item.topic, item.synonymGroup, wordSource(item),
        vocabNoteFor(notes.value, dataId.value, item.id)]
        .some(value => String(value || '').toLowerCase().includes(query))) : filtered
    return sortBy.value ? [...matches].sort(sorters[sortBy.value]) : matches
  })

  const canExportProgress = computed(() => scope.value !== 'all' && !bookId.value && !viewScope.value && scopedItems.value.length > 0)
  const pageCount = computed(() => Math.max(1, Math.ceil(rows.value.length / PAGE_SIZE)))
  const visibleRows = computed(() => rows.value.slice(page.value * PAGE_SIZE, (page.value + 1) * PAGE_SIZE))
  const practiceRows = computed(() => {
    if (practiceScope.value === 'page') return visibleRows.value
    if (practiceScope.value === 'from-page') return rows.value.slice(page.value * PAGE_SIZE)
    if (practiceScope.value === 'picked') return scopedItems.value.filter(item => picked.value.has(item.id))
    return rows.value
  })
  const canStudy = computed(() => scopedItems.value.some(item => vocabStatus(item, now.value) !== 'scheduled'))
  const importancePatches = computed(() => {
    const patches = new Map()
    for (const item of practiceRows.value) {
      if (Number.isInteger(item.importance)) continue
      const level = seedImportance(item)
      if (level !== undefined) patches.set(item.id, { importance: level })
    }
    return patches
  })
  const matchPairs = computed(() => {
    const anchors = new Map()
    const pairs = []
    for (const item of practiceRows.value) {
      const group = typeof item.synonymGroup === 'string' && item.synonymGroup.trim().toLowerCase()
      if (!group) continue
      const first = anchors.get(group)
      if (first) pairs.push({ left: first.term, right: item.term, meaning: first.definition || item.definition })
      else anchors.set(group, item)
    }
    return pairs
  })
  const importCounts = computed(() => (pendingImport.value?.batch || []).reduce((counts, row) => {
    counts[row.status]++
    return counts
  }, { added: 0, updated: 0, unchanged: 0 }))
  const progressWordCount = computed(() => new Set(pendingProgress.value?.words.map(entry => vocabularyKey(entry.word))).size)
  const progressDuplicateCount = computed(() => (pendingProgress.value?.words.length ?? 0) - progressWordCount.value)
  const progressTitle = computed(() => {
    const progress = pendingProgress.value
    if (!progress) return ''
    return progress.name || VOCAB_STUDY_LISTS.find(entry => entry.id === progress.listId)?.title || progress.listId
  })

  watch([importance, risk, sortBy, minimumMisses, topic, bin], () => { page.value = 0 })
  watch(topics, names => { if (topic.value && !names.includes(topic.value)) topic.value = '' })
  watch(pageCount, count => { if (page.value >= count) page.value = count - 1 })

  function jumpToPage(requested) {
    if (Number.isFinite(requested)) page.value = Math.min(pageCount.value, Math.max(1, Math.trunc(requested))) - 1
    return page.value + 1
  }

  function statusOf(item) {
    return studyWordStatus(item, masteryTarget.value, now.value)
  }

  function startMutation(action) {
    if (mutating.value) return false
    mutating.value = action
    actionError.value = ''
    notice.value = ''
    return true
  }

  // `silent` refreshes in place for device sync: no loading state, and a failure keeps what is shown.
  async function load({ silent = false, inventory, initial = false } = {}) {
    const generation = ++loadGeneration
    if (!silent) {
      loading.value = true
      loadError.value = ''
    }
    try {
      const keys = [VOCAB_CUSTOM_LISTS_KEY, VOCAB_NOTES_KEY, VOCAB_STUDY_PLAN_KEY]
      if (initial && rememberKey) keys.push(rememberKey)
      const snapshot = (initial && initialPreferences) ? initialPreferences() : readPreferenceSnapshot(keys)
      if (initial && rememberKey) {
        const saved = (await snapshot).get(rememberKey)
        if (generation !== loadGeneration) return
        if (typeof saved === 'string' && saved) applyListId(saved)
      }
      const book = bookId.value
      const unit = unitId.value
      const [catalogue, personal, sections, members, prefs, contentSettings, orderSettings, spellingSettings, savedMetadata, lexiconOrder, mistakes] = await Promise.all([
        listBooks(),
        inventory ?? (initial ? initialInventory?.() : undefined) ?? loadPersonalVocabulary(),
        book ? listBookUnits(book) : [],
        book ? listBookMemberIds(book, unit) : [],
        snapshot,
        listSettings('vocabulary-list-content'),
        listSettings('vocabulary-list-order'),
        listSettings('vocabulary-spelling'),
        listVocabularyMetadata(),
        loadCoreVocabularyIndex(),
        loadWordbookAnswerSummary(null).catch(() => [])
      ])
      const [savedLists, savedNotes] = await Promise.all([loadCustomVocabLists(prefs), readVocabNotes(prefs)])
      if (generation !== loadGeneration) return
      const scoped = book ? bookVocabulary(members, personal) : []
      namedLists.value = savedLists
      const known = viewScopeOf(scope.value) || VOCAB_STUDY_LISTS.some(entry => entry.id === scope.value)
        || savedLists.some(entry => entry.id === scope.value) || (book && (catalogue || []).some(entry => entry.id === book))
      if (!known) {
        scope.value = DEFAULT_SCOPE
        unitId.value = ''
      }
      notes.value = savedNotes
      listContent.value = contentSettings.items
      restoredOrder.value = orderSettings.items
      spellingEvidence.value = new Map(spellingSettings.items.map(entry => [entry.key, entry.value]))
      progressMetadata.value = savedMetadata
      plan.value = prefs.get(VOCAB_STUDY_PLAN_KEY) || {}
      books.value = (catalogue || []).filter(book => !lanBlocksProvider(book.provider))
      units.value = sections || []
      allItems.value = personal
      coreOrder.value = lexiconOrder
      bookItems.value = scoped
      dictationMisses.value = new Map(mistakes.filter(row => row.mode === 'dictation')
        .map(row => [row.itemId, row.attempts - row.correct]))
      now.value = Date.now()
    } catch {
      if (generation === loadGeneration && !silent) loadError.value = t('vocabulary.could-not-load-the-word-list-try')
    } finally {
      if (generation === loadGeneration && !silent) loading.value = false
    }
  }

  /** First load: restores the remembered scope, if this view remembers one. */
  async function start() {
    await load({ initial: true })
  }

  function resetFilters() {
    keyword.value = ''
    bin.value = ''
    page.value = 0
    importance.value = 'all'
    risk.value = ''
    topic.value = ''
    picked.value.clear()
    copyTo.value = ''
  }

  function remember() {
    if (rememberKey) preferences.set(rememberKey, studyListId.value)
  }

  function chooseScope(value) {
    scope.value = value
    return chooseUnit('')
  }

  function chooseUnit(value) {
    unitId.value = value
    resetFilters()
    remember()
    return load({ inventory: loading.value || loadError.value ? undefined : allItems.value })
  }

  async function notifyChanged() {
    if (!mounted) return
    onChanged()
    await load()
  }

  async function refreshSourceItems() {
    onChanged()
    try {
      const items = await loadPersonalVocabulary()
      if (mounted) allItems.value = items
    } catch {
      if (mounted) actionError.value = t('vocabulary.could-not-refresh-the-word-list')
    }
  }

  async function saveListContent(listId, patches) {
    if (!Object.keys(patches).length) return
    const { items } = await listSettings('vocabulary-list-content')
    const stored = items.find(entry => entry.key === listId)
    if (stored && (!stored.value || typeof stored.value !== 'object' || Array.isArray(stored.value))) {
      throw new Error('List content is unreadable; refusing to overwrite it.')
    }
    const saved = stored?.value || {}
    const next = { ...saved }
    for (const [id, patch] of Object.entries(patches)) {
      Object.defineProperty(next, id, { value: { ...saved[id], ...patch }, enumerable: true, configurable: true })
    }
    await upsertSetting('vocabulary-list-content', listId, next)
    listContent.value = [...listContent.value.filter(row => row.key !== listId), { key: listId, value: next }]
  }

  async function saveLearningValue(item, field, value, input) {
    if (!startMutation('learning-value')) return
    try {
      await saveListContent(dataId.value, { [item.id]: { [field]: value } })
      onChanged()
      return true
    } catch (failure) {
      if (input) input.value = bookImportance(item)
      actionError.value = formatVocabularyWriteError(failure, 'vocabulary.could-not-save-the-entry-try-again')
    } finally {
      mutating.value = ''
    }
  }

  async function markPronunciation(item) {
    const value = !item.pronunciationRisk
    if (await saveLearningValue(item, 'pronunciationRisk', value)) item.pronunciationRisk = value
  }

  async function applyFrequencyImportance() {
    if (!importancePatches.value.size || !startMutation('grade-by-frequency')) return
    const patches = Object.fromEntries(importancePatches.value)
    try {
      await saveListContent(dataId.value, patches)
      onChanged()
      notice.value = t('vocabulary.graded-by-frequency', { count: Object.keys(patches).length })
    } catch (failure) {
      actionError.value = formatVocabularyWriteError(failure, 'vocabulary.could-not-save-the-entry-try-again')
    } finally {
      mutating.value = ''
    }
  }

  function togglePicked(id, checked) {
    if (checked) picked.value.add(id)
    else picked.value.delete(id)
  }

  async function copyPicked() {
    const target = copyTo.value
    const title = copyTitle.value
    if (!target && (!title || namedLists.value.some(list => list.title.toLowerCase() === title.toLowerCase()))) {
      actionError.value = t('vocabulary.a-word-list-with-this-name-already')
      return
    }
    if (!startMutation('copy-picked')) return
    try {
      const content = listContent.value.find(row => row.key === dataId.value)?.value
      const words = scopedItems.value.filter(item => picked.value.has(item.id)).map(item => {
        const { id, term, definition, example, phonetic, freq, importance, pronunciationRisk, spellingRisk, topic, synonymGroup } = item
        const clearFields = ['definition', 'example', 'phonetic', 'topic', 'synonymGroup']
          .filter(field => content?.[id]?.[field] === null)
        return { term, definition, example, phonetic, freq, importance, pronunciationRisk, spellingRisk, topic, synonymGroup, clearFields }
      })
      if (!words.length) return
      const id = target || `list:${crypto.randomUUID()}`
      const counts = await mergeVocabularyWordList(id, words, target ? undefined : title)
      picked.value.clear()
      copyTitle.value = ''
      notice.value = t('vocabulary.copied-count', { count: counts.added })
      await notifyChanged()
    } catch (failure) {
      actionError.value = formatVocabularyWriteError(failure, 'vocabulary.could-not-add-the-word-to-the')
    } finally {
      mutating.value = ''
    }
  }

  async function importMistakes() {
    if (!startMutation('mistakes')) return
    try {
      const result = await idictation.importMistakes()
      if (!mounted) return
      if (!result) {
        notice.value = t('vocabulary.there-are-no-missed-words-to-import')
        return
      }
      scope.value = 'book:' + result.bookId
      unitId.value = result.unitId
      resetFilters()
      notice.value = t('vocabulary.imported-mistake-records', { p0: (result.imported) })
      await notifyChanged()
    } catch (failure) {
      actionError.value = formatVocabularyWriteError(failure, 'vocabulary.could-not-import-missed-words-try-again')
    } finally {
      mutating.value = ''
    }
  }

  // Each change is applied to the stored lists, not to this page's copy of them.
  async function persistLists(update) {
    namedLists.value = await updateCustomVocabLists(update)
    onChanged()
  }

  async function toggleDictationFavorite(item) {
    if (!startMutation('dictation-favorite')) return
    try {
      const added = !dictationFavorites.value.has(item.id)
      await persistLists(lists => changeDictationFavorite(lists, item.id, added))
      notice.value = added ? t('vocabulary.saved-2', { p0: (item.term) }) : t('vocabulary.removed-from-favourites', { p0: (item.term) })
    } catch {
      actionError.value = t('vocabulary.could-not-save-dictation-favourites-try-again')
    } finally {
      mutating.value = ''
    }
  }

  function addListMember(listId, itemId) {
    return persistLists(lists => lists.map(list => list.id === listId
      ? { ...list, members: [...new Set([...list.members, itemId])] }
      : list))
  }

  async function createList() {
    const title = listName.value
    if (!title || !startMutation('new-list')) return
    try {
      if (namedLists.value.some(list => list.title.toLowerCase() === title.toLowerCase())) {
        actionError.value = t('vocabulary.a-word-list-with-this-name-already')
        return
      }
      const id = `list:${crypto.randomUUID()}`
      await persistLists(lists => [...lists, { id, title, members: [] }])
      scope.value = id
      unitId.value = ''
      resetFilters()
      listName.value = ''
      notice.value = t('vocabulary.created', { p0: (title) })
    } catch {
      actionError.value = t('vocabulary.could-not-create-the-word-list-try')
    } finally {
      mutating.value = ''
    }
  }

  async function assignWord(item, listId) {
    const list = namedLists.value.find(entry => entry.id === listId)
    if (!list || !startMutation('assign')) return
    try {
      await addListMember(list.id, item.id)
      notice.value = t('vocabulary.added-to', { p0: (item.term), p1: (list.title) })
    } catch {
      actionError.value = t('vocabulary.could-not-add-the-word-to-the')
    } finally {
      mutating.value = ''
    }
  }

  async function addWord() {
    const term = manualTerm.value
    const definition = manualMeaning.value
    if (!vocabularyKey(term) || !startMutation('manual')) return
    const target = namedList.value
    try {
      const saved = allItems.value.find(item => item.normalizedTerm === vocabularyKey(term))
      const listId = target?.id || 'custom'
      const item = saved && (target || saved.tags?.includes('custom')) ? saved : (await upsertVocab({
        term: saved?.term || term,
        tags: target ? [] : ['custom']
      })).item
      if (definition) await saveListContent(listId, { [item.id]: { definition } })
      if (target) await addListMember(listId, item.id)
      scope.value = listId
      unitId.value = ''
      resetFilters()
      notice.value = t('vocabulary.saved-3', { p0: (term) })
      manualTerm.value = ''
      manualMeaning.value = ''
      await notifyChanged()
    } catch {
      actionError.value = t('vocabulary.could-not-save-try-again')
    } finally {
      mutating.value = ''
    }
  }

  function askRemove(item) {
    removing.value = { ...item, listId: canEditScope.value ? dataId.value : null }
    removeDialog.value?.showModal()
  }

  function askClearList() {
    if (!canEditScope.value || lanHides('vocab-clear-list')) return
    removing.value = { clear: true, listId: dataId.value, title: scopeTitle.value }
    removeDialog.value?.showModal()
  }

  async function removeWord() {
    const item = removing.value
    if (!item || !startMutation('remove')) return
    removeDialog.value?.close()
    removing.value = null
    try {
      if (item.listId) {
        const named = item.listId.startsWith('list:')
        const removed = await removeCapturedVocabItems(item.listId, item.clear ? null : item.id)
        if (!removed && !named) throw new Error('Vocabulary item absent')
        if (named) await reloadTauriPreferences()
      } else if (!await deleteVocab(item.id)) {
        throw new Error('Vocabulary item absent')
      }
      await notifyChanged()
      notice.value = item.clear ? t('vocabulary.cleared', { p0: (item.title) }) : t('vocabulary.removed', { p0: (item.term) })
    } catch {
      actionError.value = t('vocabulary.could-not-remove-try-again')
    } finally {
      mutating.value = ''
    }
  }

  async function importFile(event) {
    const input = event.target
    const file = input.files?.[0]
    input.value = ''
    if (file) await stagePickedFile(file)
  }

  async function stagePickedFile(file) {
    if (!canPickImport.value || !startMutation('file')) return
    try {
      if (file.size > 16_000_000) throw new Error(t('vocabulary.the-file-exceeds-16-mb'))
      if (/\.xlsx$/i.test(file.name) && file.size > 2_000_000) throw new Error(t('vocabulary.the-word-list-file-exceeds-2-mb'))
      const { entries, progress } = await readVocabularyImport(file)
      if (!mounted) return
      if (progress) {
        showProgressRestore(progress)
        return
      }
      if (file.size > 2_000_000) throw new Error(t('vocabulary.the-word-list-file-exceeds-2-mb'))
      showWordImport(entries)
    } catch (failure) {
      actionError.value = failure instanceof SyntaxError ? t('vocabulary.the-json-word-list-is-invalid') : (formatUiError(failure, 'vocabulary.could-not-import-try-again'))
    } finally {
      mutating.value = ''
    }
  }

  function showWordImport(entries) {
    if (!canEditWordDetails.value) throw new Error(t('vocabulary.choose-a-local-word-list-to-import'))
    const batch = stageVocabularyImport(entries, allItems.value, scopedItems.value)
    importError.value = ''
    pendingImport.value = { listId: dataId.value, title: scopeTitle.value, batch, entries: [...entries.values()] }
    importDialog.value?.showModal()
  }

  function stagePastedWords() {
    if (!canPickImport.value || !startMutation('paste')) return
    try {
      if (new Blob([pastedWords.value]).size > 2_000_000) throw new Error(t('vocabulary.the-word-list-file-exceeds-2-mb'))
      showWordImport(parseVocabularyFile('pasted.tsv', pastedWords.value))
    } catch (failure) {
      actionError.value = formatUiError(failure, 'vocabulary.could-not-import-try-again')
    } finally {
      mutating.value = ''
    }
  }

  async function applyVocabularyImport() {
    const pending = pendingImport.value
    if (!pending || !startMutation('apply-file')) return
    const { listId, title, entries } = pending
    importError.value = ''
    try {
      const counts = await mergeVocabularyWordList(listId, entries)
      importDialog.value?.close()
      resetFilters()
      notice.value = t('vocabulary.imported-to-new-updated', { p0: (title), p1: (counts.added), p2: (counts.updated) })
      await notifyChanged()
    } catch (failure) {
      importError.value = formatVocabularyWriteError(failure, 'vocabulary.could-not-import-the-list-try-again')
    } finally {
      mutating.value = ''
    }
  }

  function openWordEditor(item) {
    const listId = dataId.value
    wordEdit.value = {
      id: item.id, term: item.term, title: scopeTitle.value, listId, original: item,
      definition: item.definition || '', example: item.example || '', phonetic: item.phonetic || '',
      topic: item.topic || '', synonymGroup: item.synonymGroup || '',
      note: vocabNoteFor(notes.value, listId, item.id)
    }
    editError.value = ''
    editDialog.value?.showModal()
  }

  async function saveWordEditor() {
    const edit = wordEdit.value
    if (!edit || !startMutation('edit')) return
    const { id, listId, term, definition, example, phonetic, topic, synonymGroup, note, original } = edit
    editError.value = ''
    try {
      const patch = Object.fromEntries(Object.entries({ definition, example, phonetic, topic, synonymGroup })
        .filter(([field, value]) => value !== (original[field] || ''))
        .map(([field, value]) => [field, value || null]))
      if (Object.keys(patch).length) await saveListContent(listId, { [id]: patch })
      if (note !== vocabNoteFor(notes.value, listId, id)) notes.value = await saveVocabNote(listId, id, note)
      editDialog.value?.close()
      notice.value = t('vocabulary.saved-3', { p0: (term) })
      await notifyChanged()
    } catch {
      editError.value = t('vocabulary.could-not-save-the-entry-try-again')
    } finally {
      mutating.value = ''
    }
  }

  async function prepareProgressRestore(event) {
    if (lanHides('vocab-restore')) return
    const input = event.target
    const file = input.files?.[0]
    input.value = ''
    if (!file || !startMutation('read-progress')) return
    try {
      if (file.size > 16_000_000) throw new Error(t('vocabulary.the-progress-backup-exceeds-16-mb'))
      const progress = parseVocabularyProgress(await file.text())
      if (mounted) showProgressRestore(progress)
    } catch (failure) {
      actionError.value = failure instanceof SyntaxError ? t('vocabulary.the-progress-backup-json-is-invalid') : (formatUiError(failure, 'vocabulary.could-not-read-the-progress-backup'))
    } finally {
      mutating.value = ''
    }
  }

  function showProgressRestore(progress) {
    pendingProgress.value = progress
    progressDialog.value?.showModal()
  }

  function cancelProgressRestore() {
    pendingProgress.value = null
    progressDialog.value?.close()
  }

  async function applyProgressRestore() {
    const progress = pendingProgress.value
    if (!progress || !startMutation('restore-progress')) return
    cancelProgressRestore()
    try {
      const listId = await restoreVocabularyProgress(progress)
      if (mounted) onRestored(listId)
    } catch (failure) {
      actionError.value = formatVocabularyWriteError(failure, 'vocabulary.could-not-restore-try-again')
    } finally {
      mutating.value = ''
    }
  }

  async function exportProgress() {
    if (!startMutation('export-progress')) return
    try {
      const isSpelling = Boolean(dataList.value?.spellingField)
      const items = isSpelling ? scopedItems.value.map(item => ({ ...item, definition: item.definition || t('vocabulary.no-chinese-definition-available') })) : scopedItems.value
      const listId = studyListId.value
      const prefs = await readPreferenceSnapshot([VOCAB_STUDY_PLAN_KEY, VOCAB_NOTES_KEY])
      const savedPlan = vocabStudyPlanForList(prefs.get(VOCAB_STUDY_PLAN_KEY) || {}, listId)
      const allNotes = await readVocabNotes(prefs)
      const itemNotes = Object.fromEntries(items.map(item => [item.id, vocabNoteFor(allNotes, listId, item.id)]))
      const metadata = Object.fromEntries(items.map(item => {
        const saved = scopedMetadata.value.get(item.id)
        const evidence = spellingEvidenceForList(spellingEvidence.value.get(item.id), listId)
        if (!evidence) return [item.id, saved]
        return [item.id, { ...saved, examId: evidence.assetId ?? saved?.examId,
          questionId: evidence.entry?.questionId ?? saved?.questionId,
          userInput: evidence.entry?.userInput ?? saved?.userInput,
          errorCount: accumulatedSpellingCount(evidence.count, saved?.errorCount) }]
      }))
      const progress = buildVocabularyProgress({ items, listId, title: scopeTitle.value, plan: savedPlan, notes: itemNotes, metadata })
      downloadTextFile(`${APP_SLUG}-vocabulary-progress.json`, JSON.stringify(progress, null, 2), 'application/json')
      notice.value = t('vocabulary.learning-progress-exported')
    } catch {
      actionError.value = t('vocabulary.could-not-export-learning-progress-try-again')
    } finally {
      mutating.value = ''
    }
  }

  function exportWords() {
    const words = rows.value.map(item => ({ word: item.term, meaning: item.definition, phonetic: item.phonetic, example: item.example }))
    downloadTextFile(`${APP_SLUG}-vocabulary.json`, JSON.stringify({ words }, null, 2), 'application/json')
  }

  function exportWordList() {
    const items = scopedItems.value.map(item => ({ ...item, freq: item.freq ?? scopedMetadata.value.get(item.id)?.freq }))
    const payload = buildShareableWordList(items, studyListId.value, scopeTitle.value)
    downloadTextFile(`${APP_SLUG}-shareable-wordlist.json`, JSON.stringify(payload, null, 2), 'application/json')
    notice.value = t('vocabulary.shareable-word-list-exported')
  }

  return {
    PAGE_SIZE, busy, start, load, chooseScope, chooseUnit, resetFilters, notifyChanged, refreshSourceItems,
    allItems, namedLists, books, units, scope, unitId, keyword, bin, page, importance, risk, minimumMisses, sortBy, topic,
    practiceScope, shuffle, mapView, picking, picked, copyTo, copyTitle, now, notes, loading, loadError, actionError, notice, mutating,
    listName, manualTerm, manualMeaning, pastedWords, pendingImport, importError, importCounts, wordEdit, editError,
    pendingProgress, progressWordCount, progressDuplicateCount, progressTitle, removing,
    importDialog, editDialog, progressDialog, removeDialog,
    bookId, selectedBook, unitTitle, studyListId, dataId, viewScope, builtInList, namedList, dictationFavorites,
    canEditScope, canDelete, canEditWordDetails, canPickImport, canExportProgress, canStudy, masteryTarget, scopeTitle, listCounts,
    scopedItems, scopedReviews, topics, rows, visibleRows, pageCount, practiceRows, importancePatches, matchPairs,
    bookImportance, misspellings, wordSource, statusOf, jumpToPage,
    saveLearningValue, markPronunciation, applyFrequencyImportance, togglePicked, copyPicked, importMistakes,
    toggleDictationFavorite, createList, assignWord, addWord, askRemove, askClearList, removeWord,
    importFile, stagePickedFile, stagePastedWords, applyVocabularyImport, openWordEditor, saveWordEditor,
    prepareProgressRestore, cancelProgressRestore, applyProgressRestore, exportProgress, exportWords, exportWordList
  }
}
