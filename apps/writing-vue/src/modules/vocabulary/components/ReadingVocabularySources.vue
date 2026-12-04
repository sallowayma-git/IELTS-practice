<template>
  <section class="card reading-sources" aria-labelledby="reading-sources-title">
    <header class="reading-sources__head">
      <div>
        <h3 id="reading-sources-title">{{ embeddedAsset ? '阅读生词' : '阅读生词来源' }}</h3>
        <p class="section-meta">{{ sources.length }} 篇文章 · {{ rows.length }} 词 · {{ occurrenceCount }} 处高亮</p>
      </div>
      <button class="btn btn-secondary btn-sm" type="button" @click="$emit('close')">{{ embeddedAsset ? '返回原文' : '返回词库' }}</button>
    </header>

    <p v-if="loading" role="status">正在读取本地阅读来源…</p>
    <template v-else>
      <p v-if="error" class="inline-message inline-message-error" role="alert">{{ error }}</p>
      <p v-if="exportStatus" class="section-meta" role="status">{{ exportStatus }}</p>
      <p v-if="removedOccurrence" class="section-meta" role="status">
        已移除这一处高亮。
        <button class="btn btn-ghost btn-sm" type="button" :disabled="busy" @click="undoOccurrence">撤销</button>
      </p>
      <p v-if="unmatchedArticles" class="section-meta">{{ unmatchedArticles }} 篇旧版阅读来源待匹配。</p>
      <div class="reading-sources__actions">
        <label>查看范围
          <select v-model="scope" class="input" aria-label="查看阅读生词范围">
            <option value="">全部文章</option>
            <option v-if="embeddedAsset" :value="embeddedAsset.id">本篇文章</option>
            <option v-for="source in embeddedAsset ? [] : sources" :key="source.id" :value="source.id">{{ source.title }}</option>
          </select>
        </label>
        <button v-if="scope" class="btn btn-secondary btn-sm" type="button" :disabled="exporting" @click="exportTxt(scope)">
          导出本篇生词 TXT
        </button>
        <button class="btn btn-secondary btn-sm" type="button" :disabled="exporting" @click="exportTxt('')">
          导出全部阅读生词 TXT
        </button>
        <RouterLink v-if="!embeddedAsset && selectedSource?.canOpen" class="btn btn-secondary btn-sm" :to="sourceRoute(selectedSource)">
          打开原文
        </RouterLink>
        <button v-if="selectedSource && rows.length" class="btn btn-ghost btn-sm" type="button" :disabled="busy"
          @click="askRemove(null, '清空本篇生词')">清空本篇生词</button>
      </div>

      <details v-if="!embeddedAsset" class="reading-sources__finder">
        <summary>导入旧版阅读生词备份</summary>
        <div class="reading-sources__actions">
          <label>选择旧版 Atlas JSON 备份
            <input class="input" type="file" accept=".json,application/json" :disabled="busy" @change="previewBackupFile">
          </label>
          <button v-if="savedBackup" class="btn btn-secondary btn-sm" type="button" :disabled="busy"
            @click="previewBackup(savedBackup)">重新匹配已保存备份</button>
        </div>
        <p v-if="backupMessage" class="section-meta" role="status">{{ backupMessage }}</p>
        <div v-if="pendingBackup" class="reading-sources__actions">
          <p class="section-meta">
            {{ pendingBackup.projection.articles.length }} 篇可关联 · {{ pendingBackup.newWords.length }} 个新词 ·
            {{ pendingBackup.projection.occurrences.length }} 处待打开原文定位 ·
            {{ pendingBackup.projection.missingArticles }} 篇未匹配 · {{ pendingBackup.projection.missingOccurrences }} 处暂不可定位
          </p>
          <button class="btn btn-primary btn-sm" type="button" :disabled="busy" @click="commitBackup">确认导入</button>
        </div>
      </details>

      <details v-if="!embeddedAsset && availableAssets.length" class="reading-sources__finder">
        <summary>浏览阅读题库</summary>
        <input v-model.trim="keyword" class="input" type="search" placeholder="搜索文章标题" aria-label="搜索阅读来源">
        <ul>
          <li v-for="asset in articleResults" :key="asset.id">
            <button class="btn btn-ghost btn-sm" type="button" :disabled="busy" @click="rememberSource(asset)">
              {{ asset.title }}
            </button>
          </li>
        </ul>
        <p v-if="!articleResults.length">没有匹配的文章。</p>
      </details>

      <section v-if="!embeddedAsset" class="reading-shelf" aria-labelledby="reading-shelf-title">
        <div class="reading-sources__head">
          <h4 id="reading-shelf-title">阅读书架</h4>
          <span class="section-meta">{{ filteredShelf.length }} 篇</span>
        </div>
        <div class="reading-sources__actions">
          <input v-model.trim="shelfQuery" class="input" type="search" aria-label="搜索阅读书架" placeholder="搜索标题、题源或生词">
          <select v-model="shelfSort" class="input" aria-label="阅读书架排序">
            <option value="recent">最近阅读</option>
            <option value="words">生词最多</option>
            <option value="title">文章标题</option>
          </select>
          <label class="reading-shelf__filter"><input v-model="shelfHasWords" type="checkbox"> 只看有生词的文章</label>
        </div>
        <p v-if="!sources.length" class="section-meta">打开一篇原文或划词收藏后，文章会出现在书架。</p>
        <p v-else-if="!filteredShelf.length" class="section-meta">没有匹配的文章。</p>
        <div v-else class="reading-shelf__grid">
          <article v-for="source in visibleShelf" :key="source.id" class="reading-shelf__article">
            <div class="reading-sources__head">
              <span class="section-meta">{{ source.category }} · {{ source.sourceLabel }}</span>
              <span class="tag tag-neutral">{{ source.terms.length }} 个生词</span>
            </div>
            <h5>{{ source.title }}</h5>
            <p v-if="source.lastActivityAt" class="section-meta">{{ shelfDate.format(source.lastActivityAt) }}</p>
            <p v-if="!source.canOpen" class="section-meta">原文暂不可用，可继续查看和导出生词。</p>
            <ul v-if="source.terms.length" class="reading-shelf__preview" aria-label="生词预览">
              <li v-for="term in source.terms.slice(0, 5)" :key="term">
                <span lang="en">{{ term }}</span> <WordPronunciation :term="term" />
              </li>
            </ul>
            <div class="reading-sources__actions reading-shelf__actions">
              <RouterLink v-if="source.canOpen" class="btn btn-primary btn-sm" :to="sourceRoute(source)">打开原文</RouterLink>
              <RouterLink v-if="source.canPractice" class="btn btn-secondary btn-sm" :to="{ name: 'PracticeReading', params: { assetId: source.id } }">做题</RouterLink>
              <button class="btn btn-secondary btn-sm" type="button" :disabled="!source.terms.length" @click="viewSourceWords(source.id)">查看生词</button>
              <button class="btn btn-ghost btn-sm" type="button" :disabled="exporting" @click="exportTxt(source.id)">导出 TXT</button>
              <button class="btn btn-ghost btn-sm" type="button" :disabled="busy" @click="askRemoveArticle(source)">移出书架</button>
            </div>
          </article>
        </div>
        <nav v-if="shelfPageCount > 1" class="reading-sources__actions" aria-label="阅读书架分页">
          <button class="btn btn-secondary btn-sm" type="button" :disabled="shelfPage === 0" @click="shelfPage--">上一页</button>
          <span>{{ shelfPage + 1 }} / {{ shelfPageCount }}</span>
          <button class="btn btn-secondary btn-sm" type="button" :disabled="shelfPage + 1 >= shelfPageCount" @click="shelfPage++">下一页</button>
        </nav>
      </section>

      <h4 ref="wordHeading" class="reading-sources__word-heading" tabindex="-1">{{ scope ? '本篇生词' : '全部阅读生词' }}</h4>
      <form v-if="manualSource && !manualSource.unmatched" class="reading-sources__actions" @submit.prevent="associateWord">
        <label>手动关联生词
          <input v-model.trim="manualTerm" class="input" placeholder="输入英文单词" maxlength="120" required>
        </label>
        <button class="btn btn-primary btn-sm" type="submit" :disabled="busy">添加到本篇</button>
      </form>

      <p v-if="!rows.length" class="section-meta reading-sources__empty">这个范围还没有阅读生词。</p>
      <div v-else class="list">
        <article v-for="row in visibleRows" :key="row.item.id" class="list-row reading-sources__word" data-reading-vocab-row>
          <div class="list-row-main">
            <header class="reading-sources__head">
              <strong lang="en">{{ row.item.term }}</strong>
              <WordPronunciation :term="row.item.term" />
            </header>
            <p v-if="row.item.definition">{{ row.item.definition }}</p>
            <details v-for="entry in row.entries" :key="entry.source.id" class="reading-sources__occurrences">
              <summary>{{ entry.source.title }} · {{ entry.occurrences.length }} 处高亮
                <span v-if="entry.pending"> · {{ entry.pending }} 处待定位</span>
              </summary>
              <ul v-if="entry.occurrences.length">
                <li v-for="occurrence in entry.occurrences" :key="occurrence.id">
                  <span lang="en">{{ occurrence.context || occurrence.quote }}</span>
                  <button v-if="entry.source.id === embeddedAsset?.id" class="btn btn-ghost btn-sm" type="button"
                    @click="$emit('locate', occurrence.id)">在原文定位</button>
                  <RouterLink v-else-if="entry.source.canOpen" :to="sourceRoute(entry.source, occurrence)">在原文定位</RouterLink>
                  <button class="btn btn-ghost btn-sm" type="button" :disabled="busy"
                    @click="removeOccurrence(entry.source.id, occurrence)">移除这一处高亮</button>
                </li>
              </ul>
              <RouterLink v-else-if="entry.source.canOpen && entry.source.id !== embeddedAsset?.id" :to="sourceRoute(entry.source)">查看文章</RouterLink>
            </details>
          </div>
          <button v-if="selectedSource" class="btn btn-ghost btn-sm" type="button" :disabled="busy"
            :aria-label="'从本篇移除 ' + row.item.term" @click="askRemove([row.item.id], '从本篇移除 ' + row.item.term)">
            从本篇移除
          </button>
        </article>
      </div>
      <nav v-if="pageCount > 1" class="reading-sources__actions" aria-label="阅读来源分页">
        <button class="btn btn-secondary btn-sm" type="button" :disabled="page === 0" @click="page--">上一页</button>
        <span>{{ page + 1 }} / {{ pageCount }}</span>
        <button class="btn btn-secondary btn-sm" type="button" :disabled="page + 1 >= pageCount" @click="page++">下一页</button>
      </nav>
    </template>

    <dialog ref="removeDialog" class="card reading-sources__dialog" aria-labelledby="reading-source-remove-title">
      <h3 id="reading-source-remove-title">{{ removal?.title }}</h3>
      <p v-if="removal?.article">这篇文章的书架记录和生词关联会被移除。练习记录和生词学习进度仍可使用。</p>
      <p v-else>移除后，其他文章中的记录和生词学习进度仍可以使用。</p>
      <div class="reading-sources__actions">
        <button type="button" class="btn btn-secondary btn-sm" @click="removeDialog?.close()">取消</button>
        <button type="button" class="btn btn-danger btn-sm" :disabled="busy" @click="removeWords">确认移除</button>
      </div>
    </dialog>
  </section>
</template>

<script setup>
import { computed, nextTick, onMounted, ref, watch } from 'vue'
import { useRoute } from 'vue-router'
import { listVocab, lookupDictionary, upsertVocab } from '@/api/enrichment-repository.js'
import { isJiufenAsset } from '@/api/jiufen.js'
import { isIdictationMaterial, isIdictationReading } from '@/api/idictation.js'
import { listReadingAssets } from '@/api/reading-repository.js'
import { downloadTextFile } from '@/modules/history/export.js'
import { loadVocabulary } from '../loadVocabulary.js'
import { vocabularyKey } from '../vocabFileIO.js'
import WordPronunciation from './WordPronunciation.vue'
import {
  addReadingVocabSourceWord,
  formatReadingVocabTxt,
  getReadingVocabImport,
  readReadingVocabSources,
  readingVocabSourceItemIds,
  readingVocabSourceKey,
  rememberReadingVocabSource,
  removeReadingVocabOccurrence,
  removeReadingVocabShelfArticle,
  removeReadingVocabSourceWords,
  restoreReadingVocabOccurrence
} from '../readingVocabOccurrences.js'
import {
  commitReadingVocabImport, mergeReadingVocabImports, planReadingVocabImport, removeUnavailableReadingVocab, resumeReadingVocabImports
} from '../readingVocabImport.js'
import { prepareReadingVocabImport } from '../readingVocabBackup.js'
import { hasLegacyReadingSource, readingVocabularyTxtFilename, selectReadingShelfArticles } from '../readingVocabShelf.js'

const props = defineProps({ items: { type: Array, default: () => [] }, embeddedAsset: { type: Object, default: null } })
const emit = defineEmits(['close', 'changed', 'locate'])
const route = useRoute()
const PAGE_SIZE = 25
const SHELF_PAGE_SIZE = 20
const shelfDate = new Intl.DateTimeFormat('zh-CN', { dateStyle: 'medium' })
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
const pendingBackup = ref(null)
const backupMessage = ref('')
const exporting = ref(false)
const exportStatus = ref('')
const removedOccurrence = ref(null)

const assets = computed(() => new Map(availableAssets.value.map(asset => [asset.id, asset])))
const savedBackup = computed(() => getReadingVocabImport(sourceIndex.value))
const localItems = computed(() => [...props.items, ...newItems.value])
const snapshot = computed(() => collectSources(sourceIndex.value, localItems.value, assets.value))
const words = computed(() => snapshot.value.words)
const sources = computed(() => snapshot.value.sources)
const unmatchedArticles = computed(() => snapshot.value.unmatched)
const articleResults = computed(() => availableAssets.value
  .filter(asset => !asset.pdfOnly && String(asset.title || asset.id).toLowerCase().includes(keyword.value.toLowerCase())).slice(0, 12))

function canOpenSource(id, asset) {
  return Boolean(asset && !asset.pdfOnly) || isJiufenAsset(id) || isIdictationReading(id) || isIdictationMaterial(id)
}

function createSource(id, asset, data = {}) {
  const sourceLabel = isJiufenAsset(id) ? '九分学长'
    : isIdictationReading(id) || isIdictationMaterial(id) ? '爱听写'
      : { builtin: '内置题库', imported: '导入题库' }[asset?.sourceKind] || '本地记录'
  const timestamp = value => Date.parse(value) || 0
  const lastActivityAt = (data.occurrences || []).reduce(
    (latest, row) => Math.max(latest, timestamp(row.createdAt)),
    Math.max(timestamp(data.lastVisitedAt), timestamp(data.legacyVisit?.lastVisitedAt))
  )
  return {
    id, title: asset?.title || data.sourceTitle || data.occurrences?.[0]?.sourceTitle || id,
    category: asset?.category || '雅思阅读', sourceLabel, lastActivityAt,
    canOpen: canOpenSource(id, asset),
    canPractice: !isIdictationMaterial(id) && canOpenSource(id, asset),
    pending: new Map(), words: new Map(),
    keepWhenEmpty: !data.legacyManual || Boolean(data.lastVisitedAt || data.legacyVisit),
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
    const removed = new Set(data.legacyRemoved || [])
    const anchors = new Set((data.occurrences || []).map(row => row.id))
    for (const { itemId, anchor } of data.legacyPending || []) {
      if (entry.words.has(itemId) && !removed.has(anchor.id) && !anchors.has(data.legacyFound?.[anchor.id])) {
        entry.pending.set(itemId, (entry.pending.get(itemId) || 0) + 1)
      }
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
  const backup = getReadingVocabImport(index)
  const unavailable = backup ? planReadingVocabImport(backup, catalog, []).projection.unavailable : []
  const byTerm = unavailable.length ? new Map(items.map(item => [item.normalizedTerm, item])) : null
  for (const { article, visit, terms } of unavailable) {
    const id = JSON.stringify(['legacy-article', article.id])
    const entry = { ...createSource(id, null, { sourceTitle: article.title, legacyVisit: visit }),
      unmatched: true, legacyArticleId: article.id, legacyTerms: new Map(), sourceLabel: '旧版阅读备份', canOpen: false, canPractice: false }
    for (const [normalized, { term, pending }] of terms) {
      const hint = backup.ownerHints?.[term.id]
      const existing = byTerm.get(normalized)
      if (!existing && Object.hasOwn(backup.boundItems || {}, normalized)) continue
      const word = existing || { ...hint, id: JSON.stringify(['legacy-word', term.id]), term: hint?.term || normalized }
      words.set(word.id, word)
      entry.words.set(word.id, [])
      entry.legacyTerms.set(word.id, term.id)
      if (pending) entry.pending.set(word.id, pending)
    }
    grouped.set(id, entry)
  }
  return { words, unmatched: unavailable.length,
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
const rows = computed(() => {
  const selected = scope.value ? sources.value.filter(source => source.id === scope.value) : sources.value
  const byWord = new Map()
  for (const source of selected) {
    for (const [itemId, occurrences] of source.words) {
      if (!byWord.has(itemId)) byWord.set(itemId, { item: words.value.get(itemId), entries: [] })
      byWord.get(itemId).entries.push({ source, occurrences, pending: source.pending?.get(itemId) || 0 })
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
    if (await resumeReadingVocabImports()) {
      await loadSources()
      emit('changed')
    }
    if (props.embeddedAsset) newItems.value = await readWords()
    else if (scope.value && !selectedSource.value) scope.value = ''
  } catch {
    error.value = '暂时无法读取阅读来源。'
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
    error.value = '暂时无法更新阅读生词，请重试。'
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
  removal.value = { assetId: source.id, ids: ids || [...source.words.keys()], title, legacyArticleId: source.legacyArticleId,
    termIds: ids && source.legacyTerms ? ids.map(id => source.legacyTerms.get(id)).filter(Boolean) : null }
  removeDialog.value?.showModal()
}

function askRemoveArticle(source) {
  removal.value = { assetId: source.id, ids: [...source.words.keys()], title: `移出书架「${source.title}」`, article: true,
    legacyArticleId: source.legacyArticleId }
  removeDialog.value?.showModal()
}

async function removeWords() {
  const current = removal.value
  if (!current || busy.value) return
  const remove = current.article ? removeReadingVocabShelfArticle : removeReadingVocabSourceWords
  const action = current.legacyArticleId
    ? () => removeUnavailableReadingVocab(current.legacyArticleId, { termIds: current.termIds, removeVisit: current.article }, assets.value, localItems.value)
    : () => remove(current.assetId, current.ids)
  if (await updateSources(action)) {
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
      exportStatus.value = '这个范围还没有可导出的阅读生词。'
      return
    }
    const title = assetId ? entries[0].title : '全部精读生词'
    downloadTextFile(readingVocabularyTxtFilename(title), content, 'text/plain;charset=utf-8')
  } catch {
    exportStatus.value = '暂时无法导出阅读生词，请重试。'
  } finally {
    exporting.value = false
  }
}

function previewBackup(candidate) {
  pendingBackup.value = { candidate, ...planReadingVocabImport(candidate, assets.value, localItems.value, true) }
  backupMessage.value = '未匹配的旧版记录会留在本机，可在题库或词库补全后重新匹配。'
}

async function previewBackupFile(event) {
  const input = event.target
  const file = input.files?.[0]
  if (!file) return
  pendingBackup.value = null
  busy.value = true
  try {
    const backup = JSON.parse(await file.text())
    previewBackup(mergeReadingVocabImports(savedBackup.value, prepareReadingVocabImport(backup)))
  } catch {
    backupMessage.value = '无法读取旧版 Atlas 阅读词汇备份。'
  } finally {
    busy.value = false
    input.value = ''
  }
}

async function commitBackup() {
  const pending = pendingBackup.value
  if (busy.value || !pending) return
  if (await updateSources(async () => {
    const { projection, created } = await commitReadingVocabImport(pending.candidate, assets.value, localItems.value)
    newItems.value = [...newItems.value, ...created]
    backupMessage.value = `已保存旧版备份。${projection.articles.length} 篇已匹配，${projection.missingArticles} 篇、${projection.missingAssociations} 条生词关联待匹配。`
  })) {
    pendingBackup.value = null
    emit('changed')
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
