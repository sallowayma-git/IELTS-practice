<template>
  <section class="card reading-sources" aria-labelledby="reading-sources-title">
    <header class="reading-sources__head">
      <div>
        <h3 id="reading-sources-title">{{ embeddedAsset ? t('vocabulary.reading-vocabulary') : t('vocabulary.reading-vocabulary-sources') }}</h3>
        <p class="section-meta">{{ sources.length }} {{ t('vocabulary.articles') }} {{ rows.length }} {{ t('vocabulary.words') }} {{ occurrenceCount }} {{ t('vocabulary.highlights') }}</p>
      </div>
      <button class="btn btn-secondary btn-sm" type="button" @click="$emit('close')">{{ embeddedAsset ? t('vocabulary.back-to-the-passage') : t('vocabulary.back-to-vocabulary-2') }}</button>
    </header>

    <p v-if="loading" class="section-meta" role="status">{{ t('vocabulary.loading-your-local-reading-sources') }}</p>
    <template v-else>
      <p v-if="error" class="inline-message inline-message-error" role="alert">{{ error }}</p>
      <p v-if="exportStatus" class="section-meta" role="status">{{ exportStatus }}</p>
      <p v-if="removedOccurrence" class="section-meta" role="status">
        {{ t('vocabulary.highlight-removed') }}
        <button class="btn btn-ghost btn-sm" type="button" :disabled="busy" @click="undoOccurrence">{{ t('vocabulary.undo') }}</button>
      </p>
      <div class="reading-sources__actions">
        <label>{{ t('vocabulary.scope') }}
          <select v-model="scope" class="input" :aria-label="t('vocabulary.reading-vocabulary-scope')">
            <option value="">{{ t('vocabulary.all-articles') }}</option>
            <option v-if="embeddedAsset" :value="embeddedAsset.id">{{ t('vocabulary.this-article') }}</option>
            <option v-for="source in embeddedAsset ? [] : sources" :key="source.id" :value="source.id">{{ source.title }}</option>
          </select>
        </label>
        <button v-if="scope" class="btn btn-secondary btn-sm" type="button" :disabled="exporting" @click="exportTxt(scope)">
          {{ t('vocabulary.export-this-article-s-words-as-txt') }}
        </button>
        <button class="btn btn-secondary btn-sm" type="button" :disabled="exporting" @click="exportTxt('')">
          {{ t('vocabulary.export-all-reading-words-as-txt') }}
        </button>
        <RouterLink v-if="!embeddedAsset && selectedSource?.canOpen" class="btn btn-secondary btn-sm" :to="sourceRoute(selectedSource)">
          {{ t('vocabulary.open-the-passage') }}
        </RouterLink>
        <button v-if="selectedSource && rows.length" class="btn btn-ghost btn-sm" type="button" :disabled="busy"
          @click="askRemove(null, t('vocabulary.clear-words-from-this-article'))">{{ t('vocabulary.clear-words-from-this-article') }}</button>
      </div>

      <details v-if="!embeddedAsset && availableAssets.length" class="reading-sources__finder">
        <summary>{{ t('vocabulary.browse-the-reading-bank') }}</summary>
        <input v-model.trim="keyword" class="input" type="search" :placeholder="t('vocabulary.search-article-titles')" :aria-label="t('vocabulary.search-reading-sources')">
        <ul>
          <li v-for="asset in articleResults" :key="asset.id">
            <button class="btn btn-ghost btn-sm" type="button" :disabled="busy" @click="rememberSource(asset)">
              {{ asset.title }}
            </button>
          </li>
        </ul>
        <p v-if="!articleResults.length" class="section-meta">{{ t('vocabulary.no-matching-articles') }}</p>
      </details>

      <section v-if="!embeddedAsset" class="reading-shelf" aria-labelledby="reading-shelf-title">
        <div class="reading-sources__head">
          <h4 id="reading-shelf-title">{{ t('vocabulary.reading-shelf') }}</h4>
          <span class="section-meta">{{ filteredShelf.length }} {{ t('vocabulary.articles-2') }}</span>
        </div>
        <div class="reading-sources__actions">
          <input v-model.trim="shelfQuery" class="input" type="search" :aria-label="t('vocabulary.search-the-reading-shelf')" :placeholder="t('vocabulary.search-title-source-or-vocabulary')">
          <select v-model="shelfSort" class="input" :aria-label="t('vocabulary.sort-reading-shelf')">
            <option value="recent">{{ t('vocabulary.recently-read') }}</option>
            <option value="words">{{ t('vocabulary.most-saved-words') }}</option>
            <option value="title">{{ t('vocabulary.article-title') }}</option>
          </select>
          <label class="reading-shelf__filter"><input v-model="shelfHasWords" type="checkbox"> {{ t('vocabulary.only-articles-with-saved-words') }}</label>
        </div>
        <p v-if="!sources.length" class="section-meta">{{ t('vocabulary.open-an-article-or-save-a-word') }}</p>
        <p v-else-if="!filteredShelf.length" class="section-meta">{{ t('vocabulary.no-matching-articles') }}</p>
        <div v-else class="reading-shelf__grid">
          <article v-for="source in visibleShelf" :key="source.id" class="reading-shelf__article">
            <div class="reading-sources__head">
              <span class="section-meta">{{ source.category }} · {{ source.sourceLabel }}</span>
              <span class="tag tag-neutral">{{ source.terms.length }} {{ t('vocabulary.saved-words') }}</span>
            </div>
            <h5>{{ source.title }}</h5>
            <p v-if="source.lastActivityAt" class="section-meta">{{ shelfDate(source.lastActivityAt) }}</p>
            <p v-if="!source.canOpen" class="section-meta">{{ t('vocabulary.the-passage-is-unavailable-you-can-still') }}</p>
            <ul v-if="source.terms.length" class="reading-shelf__preview" :aria-label="t('vocabulary.vocabulary-preview')">
              <li v-for="term in source.terms.slice(0, 5)" :key="term">
                <span lang="en">{{ term }}</span> <WordPronunciation :term="term" />
              </li>
            </ul>
            <div class="reading-sources__actions reading-shelf__actions">
              <RouterLink v-if="source.canOpen" class="btn btn-primary btn-sm" :to="sourceRoute(source)">{{ t('vocabulary.open-the-passage') }}</RouterLink>
              <button v-if="isIdictationReading(source.id)" class="btn btn-secondary btn-sm" type="button"
                :disabled="Boolean(openingExam)" @click="practiceExam(source)">
                {{ openingExam === source.id ? t('reading.loading') : t('vocabulary.practise') }}
              </button>
              <RouterLink v-else-if="source.canPractice" class="btn btn-secondary btn-sm" :to="{ name: 'PracticeReading', params: { assetId: source.id } }">{{ t('vocabulary.practise') }}</RouterLink>
              <button class="btn btn-secondary btn-sm" type="button" :disabled="!source.terms.length" @click="viewSourceWords(source.id)">{{ t('vocabulary.view-words') }}</button>
              <button class="btn btn-ghost btn-sm" type="button" :disabled="exporting" @click="exportTxt(source.id)">{{ t('vocabulary.export-txt') }}</button>
              <button class="btn btn-ghost btn-sm" type="button" :disabled="busy" @click="askRemoveArticle(source)">{{ t('vocabulary.remove-from-shelf') }}</button>
            </div>
            <p v-if="examError?.id === source.id" class="inline-message inline-message-error" role="alert">
              {{ t('providers.idictation.practice-unavailable', { reason: examError.message }) }}
              <RouterLink :to="readingBank">{{ t('providers.idictation.back-to-reading-bank') }}</RouterLink>
            </p>
          </article>
        </div>
        <nav v-if="shelfPageCount > 1" class="reading-sources__actions" :aria-label="t('vocabulary.reading-shelf-pagination')">
          <button class="btn btn-secondary btn-sm" type="button" :disabled="shelfPage === 0" @click="shelfPage--">{{ t('vocabulary.previous') }}</button>
          <span>{{ shelfPage + 1 }} / {{ shelfPageCount }}</span>
          <button class="btn btn-secondary btn-sm" type="button" :disabled="shelfPage + 1 >= shelfPageCount" @click="shelfPage++">{{ t('vocabulary.next') }}</button>
        </nav>
      </section>

      <h4 ref="wordHeading" class="reading-sources__word-heading" tabindex="-1">{{ scope ? t('vocabulary.words-in-this-article') : t('vocabulary.all-reading-words') }}</h4>
      <form v-if="manualSource" class="reading-sources__actions" @submit.prevent="associateWord">
        <label>{{ t('vocabulary.link-a-word-manually') }}
          <input v-model.trim="manualTerm" class="input" :placeholder="t('vocabulary.enter-an-english-word')" maxlength="120" required>
        </label>
        <button class="btn btn-primary btn-sm" type="submit" :disabled="busy">{{ t('vocabulary.add-to-this-article') }}</button>
      </form>

      <PassageVocabularyPicker v-if="embeddedAsset && passageBlocks.length" :get-texts="passageTexts"
        :excluded="savedPassageTerms" :save-words="savePassageWords" />

      <p v-if="!rows.length" class="section-meta reading-sources__empty">{{ t('vocabulary.no-words-have-been-saved-in-this') }}</p>
      <div v-else class="list">
        <article v-for="row in visibleRows" :key="row.item.id" class="list-row reading-sources__word" data-reading-vocab-row>
          <div class="list-row-main">
            <header class="reading-sources__head">
              <strong lang="en">{{ row.item.term }}</strong>
              <WordPronunciation :term="row.item.term" />
            </header>
            <p v-if="row.item.definition">{{ row.item.definition }}</p>
            <details v-for="entry in row.entries" :key="entry.source.id" class="reading-sources__occurrences">
              <summary>{{ entry.source.title }} · {{ entry.occurrences.length }} {{ t('vocabulary.highlights') }}</summary>
              <ul v-if="entry.occurrences.length">
                <li v-for="occurrence in entry.occurrences" :key="occurrence.id">
                  <span lang="en">{{ occurrence.context || occurrence.quote }}</span>
                  <button v-if="entry.source.id === embeddedAsset?.id" class="btn btn-ghost btn-sm" type="button"
                    @click="$emit('locate', occurrence.id)">{{ t('vocabulary.find-in-passage') }}</button>
                  <RouterLink v-else-if="entry.source.canOpen" :to="sourceRoute(entry.source, occurrence)">{{ t('vocabulary.find-in-passage') }}</RouterLink>
                  <button class="btn btn-ghost btn-sm" type="button" :disabled="busy"
                    @click="removeOccurrence(entry.source.id, occurrence)">{{ t('vocabulary.remove-this-highlight') }}</button>
                </li>
              </ul>
              <RouterLink v-else-if="entry.source.canOpen && entry.source.id !== embeddedAsset?.id" :to="sourceRoute(entry.source)">{{ t('vocabulary.view-article') }}</RouterLink>
            </details>
          </div>
          <button v-if="selectedSource" class="btn btn-ghost btn-sm" type="button" :disabled="busy"
            :aria-label="t('vocabulary.remove-from-this-article') + row.item.term" @click="askRemove([row.item.id], t('vocabulary.remove-from-this-article') + row.item.term)">
            {{ t('vocabulary.remove-from-this-article-2') }}
          </button>
        </article>
      </div>
      <nav v-if="pageCount > 1" class="reading-sources__actions" :aria-label="t('vocabulary.reading-sources-pagination')">
        <button class="btn btn-secondary btn-sm" type="button" :disabled="page === 0" @click="page--">{{ t('vocabulary.previous') }}</button>
        <span>{{ page + 1 }} / {{ pageCount }}</span>
        <button class="btn btn-secondary btn-sm" type="button" :disabled="page + 1 >= pageCount" @click="page++">{{ t('vocabulary.next') }}</button>
      </nav>
    </template>

    <dialog ref="removeDialog" class="card reading-sources__dialog" aria-labelledby="reading-source-remove-title">
      <h3 id="reading-source-remove-title">{{ removal?.title }}</h3>
      <p v-if="removal?.article">{{ t('vocabulary.the-shelf-entry-and-word-links-for') }}</p>
      <p v-else>{{ t('vocabulary.other-articles-and-your-vocabulary-progress-will') }}</p>
      <div class="reading-sources__actions">
        <button type="button" class="btn btn-secondary btn-sm" @click="removeDialog?.close()">{{ t('vocabulary.cancel') }}</button>
        <button type="button" class="btn btn-danger btn-sm" :disabled="busy" @click="removeWords">{{ t('vocabulary.confirm-removal') }}</button>
      </div>
    </dialog>
  </section>
</template>

<script setup>
import { t, formatUiDate } from '../../../i18n/index.js'
import { computed, nextTick, onMounted, ref, watch } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import { listVocab, lookupDictionary, upsertVocab } from '@/api/enrichment-repository.js'
import { isJiufenAsset } from '@/api/jiufen.js'
import { isIdictationMaterial, isIdictationReading } from '@/api/idictation.js'
import { openReading, readingBank } from '../../../../../../plug/idictation/readingLibrary.js'
import { listReadingAssets } from '@/api/reading-repository.js'
import { mergeVocabularyWordList } from '@/api/vocabulary-books.js'
import { downloadTextFile } from '@/modules/history/export.js'
import { loadVocabulary } from '../loadVocabulary.js'
import { vocabularyKey } from '../vocabFileIO.js'
import WordPronunciation from './WordPronunciation.vue'
import PassageVocabularyPicker from './PassageVocabularyPicker.vue'
import {
  addReadingVocabSourceWord,
  addReadingVocabSourceWords,
  formatReadingVocabTxt,
  readReadingVocabSources,
  readingVocabSourceItemIds,
  readingVocabSourceKey,
  rememberReadingVocabSource,
  removeReadingVocabOccurrence,
  removeReadingVocabShelfArticle,
  removeReadingVocabSourceWords,
  restoreReadingVocabOccurrence
} from '../readingVocabOccurrences.js'
import { hasLegacyReadingSource, readingVocabularyTxtFilename, selectReadingShelfArticles } from '../readingVocabShelf.js'

const props = defineProps({
  items: { type: Array, default: () => [] },
  embeddedAsset: { type: Object, default: null },
  passageBlocks: { type: Array, default: () => [] }
})
const emit = defineEmits(['close', 'changed', 'locate'])
const route = useRoute()
const router = useRouter()
const openingExam = ref('')
const examError = ref(null)
const PAGE_SIZE = 25
const SHELF_PAGE_SIZE = 20
const shelfDate = (value) => formatUiDate(value, { dateStyle: 'medium' })
const scope = ref(props.embeddedAsset?.id || (typeof route.query.vocabularyAsset === 'string' ? route.query.vocabularyAsset : ''))
const page = ref(0)
const keyword = ref('')
const shelfQuery = ref('')
const shelfSort = ref('recent')
const shelfHasWords = ref(false)
const shelfPage = ref(0)
const wordHeading = ref(null)
const manualTerm = ref('')
const error = ref('')
const loading = ref(true)
const busy = ref(false)
const sourceIndex = ref({})
const availableAssets = ref([])
const newItems = ref([])
const removeDialog = ref(null)
const removal = ref(null)
const exporting = ref(false)
const exportStatus = ref('')
const removedOccurrence = ref(null)

const assets = computed(() => new Map(availableAssets.value.map(asset => [asset.id, asset])))
const localItems = computed(() => [...props.items, ...newItems.value])
const snapshot = computed(() => collectSources(sourceIndex.value, localItems.value, assets.value))
const words = computed(() => snapshot.value.words)
const sources = computed(() => snapshot.value.sources)
const articleResults = computed(() => availableAssets.value
  .filter(asset => !asset.pdfOnly && String(asset.title || asset.id).toLowerCase().includes(keyword.value.toLowerCase())).slice(0, 12))

function canOpenSource(id, asset) {
  return Boolean(asset && !asset.pdfOnly) || isJiufenAsset(id) || isIdictationReading(id) || isIdictationMaterial(id)
}

function createSource(id, asset, data = {}) {
  const sourceLabel = isJiufenAsset(id) ? t('vocabulary.jiufen')
    : isIdictationReading(id) || isIdictationMaterial(id) ? t('vocabulary.idictation')
      : { builtin: t('vocabulary.built-in-question-bank'), imported: t('vocabulary.imported-question-bank') }[asset?.sourceKind] || t('vocabulary.local-record')
  const timestamp = value => Date.parse(value) || 0
  const lastActivityAt = (data.occurrences || []).reduce(
    (latest, row) => Math.max(latest, timestamp(row.createdAt)),
    timestamp(data.lastVisitedAt)
  )
  return {
    id, title: asset?.title || data.sourceTitle || data.occurrences?.[0]?.sourceTitle || id,
    category: asset?.category || t('vocabulary.ielts-reading'), sourceLabel, lastActivityAt,
    canOpen: canOpenSource(id, asset),
    canPractice: !isIdictationMaterial(id) && canOpenSource(id, asset),
    words: new Map(),
    keepWhenEmpty: true,
    shelfRemoved: Boolean(data.shelfRemoved)
  }
}

function collectSources(index, items, catalog) {
  const words = new Map(items.map(item => [item.id, item]))
  const grouped = new Map()
  for (const [key, data] of Object.entries(index)) {
    let activity, id
    try { [activity, id] = JSON.parse(key) } catch { continue }
    if (activity !== 'reading' || !id) continue
    const asset = catalog.get(id)
    const entry = createSource(id, asset, data)
    for (const itemId of readingVocabSourceItemIds(data)) {
      if (words.has(itemId)) entry.words.set(itemId, [])
    }
    for (const occurrence of data.occurrences || []) {
      if (!words.has(occurrence.itemId)) continue
      entry.words.get(occurrence.itemId)?.push(occurrence)
    }
    grouped.set(id, entry)
  }

  // Older saved words carry a first source without an occurrence record.
  for (const item of words.values()) {
    const id = item.sourceAssetId
    if (!id || !hasLegacyReadingSource(item, id, index[readingVocabSourceKey('reading', id)])) continue
    if (!grouped.has(id)) {
      const asset = catalog.get(id)
      grouped.set(id, { ...createSource(id, asset), keepWhenEmpty: false })
    }
    const entry = grouped.get(id)
    if (!entry.words.has(item.id)) entry.words.set(item.id, [])
  }
  return { words,
    sources: [...grouped.values()].filter(source => !source.shelfRemoved && (source.keepWhenEmpty || source.words.size))
      .sort((a, b) => a.title.localeCompare(b.title)) }
}

const shelf = computed(() => sources.value.map(source => ({
  ...source,
  terms: [...source.words.keys()].map(itemId => words.value.get(itemId)?.term).filter(Boolean)
})))
const filteredShelf = computed(() => selectReadingShelfArticles(shelf.value, {
  query: shelfQuery.value, sort: shelfSort.value, hasWords: shelfHasWords.value
}))
const shelfPageCount = computed(() => Math.ceil(filteredShelf.value.length / SHELF_PAGE_SIZE))
const visibleShelf = computed(() => filteredShelf.value.slice(shelfPage.value * SHELF_PAGE_SIZE, (shelfPage.value + 1) * SHELF_PAGE_SIZE))

const selectedSource = computed(() => sources.value.find(source => source.id === scope.value))
const manualSource = computed(() => props.embeddedAsset || selectedSource.value)
const savedPassageTerms = computed(() => {
  const source = sources.value.find(entry => entry.id === props.embeddedAsset?.id)
  return new Set([...(source?.words.keys() || [])].map(id => vocabularyKey(words.value.get(id)?.term)))
})
const rows = computed(() => {
  const selected = scope.value ? sources.value.filter(source => source.id === scope.value) : sources.value
  const byWord = new Map()
  for (const source of selected) {
    for (const [itemId, occurrences] of source.words) {
      if (!byWord.has(itemId)) byWord.set(itemId, { item: words.value.get(itemId), entries: [] })
      byWord.get(itemId).entries.push({ source, occurrences })
    }
  }
  return [...byWord.values()].sort((a, b) => a.item.term.localeCompare(b.item.term, 'en'))
})
const visibleRows = computed(() => rows.value.slice(page.value * PAGE_SIZE, (page.value + 1) * PAGE_SIZE))
const pageCount = computed(() => Math.ceil(rows.value.length / PAGE_SIZE))
const occurrenceCount = computed(() => rows.value.reduce((total, row) => total + row.entries
  .reduce((count, entry) => count + entry.occurrences.length, 0), 0))

watch(scope, () => { page.value = 0; manualTerm.value = '' })
watch(pageCount, count => { page.value = Math.min(page.value, Math.max(0, count - 1)) })
watch([shelfQuery, shelfSort, shelfHasWords], () => { shelfPage.value = 0 })
watch(shelfPageCount, count => { shelfPage.value = Math.min(shelfPage.value, Math.max(0, count - 1)) })

async function viewSourceWords(assetId) {
  scope.value = assetId
  await nextTick()
  wordHeading.value?.focus()
}

async function practiceExam(source) {
  if (openingExam.value) return
  const origin = route.fullPath
  openingExam.value = source.id
  examError.value = null
  try {
    const target = await openReading(source)
    if (route.fullPath === origin) await router.push(target)
  } catch (failure) {
    examError.value = { id: source.id, message: failure?.message || String(failure) }
  } finally {
    openingExam.value = ''
  }
}

function sourceRoute(source, occurrence = null) {
  return {
    name: 'PracticeReading',
    params: { assetId: source.id },
    query: { readingVocabulary: '1', ...(occurrence ? { vocabularyOccurrence: occurrence.id } : {}) }
  }
}

async function loadSources() {
  sourceIndex.value = await readReadingVocabSources()
}

const readWords = () => loadVocabulary(async (limit, offset) => (await listVocab(limit, offset)).items, 500)

onMounted(async () => {
  try {
    const [, library] = await Promise.all([loadSources(), listReadingAssets().catch(() => ({ items: [] }))])
    availableAssets.value = library.items
    if (props.embeddedAsset) newItems.value = await readWords()
    else if (scope.value && !selectedSource.value) scope.value = ''
  } catch {
    error.value = t('vocabulary.could-not-load-reading-sources')
  } finally {
    loading.value = false
  }
})

async function updateSources(action) {
  busy.value = true
  error.value = ''
  try {
    await action()
    await loadSources()
    return true
  } catch {
    error.value = t('vocabulary.could-not-update-reading-vocabulary-try-again')
    return false
  } finally {
    busy.value = false
  }
}

async function rememberSource(asset) {
  if (await updateSources(() => rememberReadingVocabSource(asset.id, asset.title))) scope.value = asset.id
}

async function associateWord() {
  const source = manualSource.value
  const term = manualTerm.value
  if (!term || !source) return
  if (await updateSources(async () => {
    const existing = localItems.value.find(item => item.normalizedTerm === vocabularyKey(term))
    const { entry } = existing ? { entry: null } : await lookupDictionary(term).catch(() => ({ entry: null }))
    const { item } = await upsertVocab({
      ...(existing ? { id: existing.id } : {}), term: existing?.term || term,
      definition: entry?.definition || entry?.meaning || existing?.definition || null,
      phonetic: entry?.phonetic || null, example: entry?.example || null,
      sourceAssetId: existing?.sourceAssetId || source.id, tags: ['reading']
    })
    if (!item) throw new Error('Vocabulary item was not returned')
    newItems.value = [...newItems.value.filter(word => word.id !== item.id), item]
    await addReadingVocabSourceWord(source.id, source.title, item.id)
  })) {
    manualTerm.value = ''
    emit('changed')
  }
}

function passageTexts() {
  const template = document.createElement('template')
  return props.passageBlocks.map(block => {
    template.innerHTML = (block.html || block.bodyHtml || '').replace(/<\/(?:p|li|div|h[1-6]|td)>|<br\b[^>]*>/gi, '$& ')
    template.content.querySelectorAll('script, style, template').forEach(node => node.remove())
    return template.content.textContent
  })
}

async function savePassageWords(entries) {
  const source = props.embeddedAsset
  if (!source || busy.value) throw new Error(t('vocabulary.could-not-save-passage-words'))
  const saved = await updateSources(async () => {
    await mergeVocabularyWordList('reading-highlights', entries.map(entry => ({ ...entry, sourceAssetId: source.id })))
    const items = await readWords()
    const keys = new Set(entries.map(row => vocabularyKey(row.term)))
    const ids = items.filter(item => keys.has(item.normalizedTerm)).map(item => item.id)
    if (ids.length !== entries.length) throw new Error('Could not locate saved vocabulary words')
    await addReadingVocabSourceWords(source.id, source.title, ids)
    newItems.value = items
    scope.value = source.id
  })
  if (!saved) throw new Error(t('vocabulary.could-not-save-passage-words'))
  emit('changed')
}

async function removeOccurrence(assetId, record) {
  if (busy.value) return
  if (await updateSources(async () => {
    const { token } = await removeReadingVocabOccurrence('reading', assetId, record)
    removedOccurrence.value = { assetId, record, token }
  })) emit('changed')
}

async function undoOccurrence() {
  const current = removedOccurrence.value
  if (!current || busy.value) return
  if (await updateSources(async () => {
    await restoreReadingVocabOccurrence('reading', current.assetId, current.record, current.token)
    removedOccurrence.value = null
  })) emit('changed')
}

function askRemove(ids, title) {
  const source = selectedSource.value
  if (!source) return
  removal.value = { assetId: source.id, ids: ids || [...source.words.keys()], title }
  removeDialog.value?.showModal()
}

function askRemoveArticle(source) {
  removal.value = { assetId: source.id, ids: [...source.words.keys()], title: t('vocabulary.remove-from-the-shelf', { p0: (source.title) }), article: true }
  removeDialog.value?.showModal()
}

async function removeWords() {
  const current = removal.value
  if (!current || busy.value) return
  const remove = current.article ? removeReadingVocabShelfArticle : removeReadingVocabSourceWords
  if (await updateSources(() => remove(current.assetId, current.ids))) {
    if (current.article && scope.value === current.assetId) scope.value = ''
    removeDialog.value?.close()
    emit('changed')
  }
}

async function exportTxt(assetId) {
  if (exporting.value) return
  exporting.value = true
  exportStatus.value = ''
  try {
    const [index, items, catalog] = await Promise.all([
      readReadingVocabSources(),
      readWords(),
      listReadingAssets().then(result => new Map(result.items.map(item => [item.id, item]))).catch(() => assets.value)
    ])
    const latest = collectSources(index, items, catalog)
    const entries = latest.sources.filter(source => !assetId || source.id === assetId)
    const content = formatReadingVocabTxt(entries.flatMap(source => [...source.words.keys()].map(id => latest.words.get(id))))
    if (!content) {
      exportStatus.value = t('vocabulary.there-are-no-reading-words-to-export')
      return
    }
    const title = assetId ? entries[0].title : t('vocabulary.all-close-reading-vocabulary')
    downloadTextFile(readingVocabularyTxtFilename(title), content, 'text/plain;charset=utf-8')
  } catch {
    exportStatus.value = t('vocabulary.could-not-export-reading-vocabulary-try-again')
  } finally {
    exporting.value = false
  }
}
</script>

<style scoped>
.reading-sources { display: grid; gap: var(--anth-space-4); }
.reading-sources__head, .reading-sources__actions {
  display: flex; flex-wrap: wrap; gap: var(--anth-space-2) var(--anth-space-4);
}
.reading-sources__head { justify-content: space-between; align-items: center; }
.reading-sources__head h3, .reading-sources__head p, .reading-sources__word p { margin: 0; }
.reading-sources__actions { align-items: end; }
.reading-sources__actions label { display: grid; gap: var(--anth-space-1); max-width: 100%; }
.reading-sources__actions .input { max-width: min(24rem, 100%); }
.reading-sources__finder .input { margin-top: var(--anth-space-2); }
.reading-sources__finder .reading-sources__actions { margin-block: var(--anth-space-2); }
.reading-sources__finder ul, .reading-sources__occurrences ul { margin-block: var(--anth-space-2); padding-inline-start: var(--anth-space-5); }
.reading-sources summary { cursor: pointer; font-weight: var(--anth-weight-medium); }
.reading-sources__word { justify-content: space-between; align-items: start; overflow-wrap: anywhere; }
.reading-sources__word .list-row-main { min-width: 0; }
.reading-sources__occurrences { margin-block: var(--anth-space-2); }
.reading-sources__occurrences :is(span, a) { display: block; }
.reading-sources__dialog { max-width: min(32rem, 95vw); color: var(--anth-ink); }
.reading-sources__dialog::backdrop { background: rgba(25, 21, 19, .45); }
.reading-shelf { display: grid; gap: var(--anth-space-3); }
.reading-shelf :is(h4, h5, p), .reading-sources__word-heading { margin: 0; }
.reading-shelf__grid {
  display: grid;
  grid-template-columns: repeat(auto-fit, minmax(min(100%, 18rem), 1fr));
  gap: var(--anth-space-3);
}
.reading-shelf__article {
  display: flex;
  flex-direction: column;
  gap: var(--anth-space-2);
  min-width: 0;
  overflow-wrap: anywhere;
  padding: var(--anth-space-4);
  border: 1px solid var(--anth-border);
  border-radius: var(--anth-radius-card);
  background: var(--anth-surface-raised);
}
.reading-shelf__article h5 { font-size: var(--anth-text-lg); }
.reading-shelf__actions { margin-top: auto; gap: var(--anth-space-2); }
.reading-shelf__preview {
  display: flex;
  flex-wrap: wrap;
  gap: var(--anth-space-2);
  padding: 0;
  margin: 0;
  list-style: none;
}
.reading-shelf__preview li { display: inline-flex; align-items: center; gap: var(--anth-space-1); }
.reading-sources__actions .reading-shelf__filter { display: flex; align-items: center; gap: var(--anth-space-2); }
.reading-sources__word-heading { scroll-margin-top: var(--anth-space-5); }
.reading-sources__empty {
  margin: 0;
  padding: var(--anth-space-4);
  border: 1px solid var(--anth-rule);
  border-radius: var(--anth-radius-sm);
  background: var(--anth-surface);
}
</style>
