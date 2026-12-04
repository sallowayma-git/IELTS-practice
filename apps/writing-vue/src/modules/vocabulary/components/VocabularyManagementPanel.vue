<template>
  <section class="vocab-management" aria-labelledby="vocab-management-title" @keydown.esc="handleEscape">
    <header class="management-head">
      <h2 id="vocab-management-title" ref="managementTitle" tabindex="-1">{{ modeTitle }}</h2>
      <button class="btn btn-secondary" type="button" :disabled="Boolean(mutating)" @click="exit">返回设置</button>
    </header>

    <CoreVocabularyCatalog v-if="tool === 'core'" :personal="allItems" @close="closeCore" />
    <VocabularyTraining v-else-if="tool === 'training'" :book-id="bookId" :unit-id="unitId"
      :mode="onlineMode" :resume="onlineResume" :title="unitTitle" @close="tool = ''" />
    <VocabularyWalkman v-else-if="tool === 'walkman'" :book-id="bookId" :unit-id="unitId"
      :title="unitTitle" @close="tool = ''" />
    <SynonymStudy v-else-if="tool === 'synonym'" @close="tool = ''" />
    <ReadingVocabularySources v-else-if="tool === 'reading-sources' && !loading && !loadError"
      :items="allItems" @close="tool = ''" @changed="refreshSourceItems" />
    <p v-else-if="tool === 'reading-sources' && loading" role="status">正在加载阅读生词…</p>
    <p v-else-if="tool === 'reading-sources'" role="alert">{{ loadError }}</p>

    <template v-else>
      <section v-if="mode !== 'browse'" class="card management-tools" :aria-label="modeTitle">
        <button v-if="mode === 'import'" class="btn btn-secondary" type="button" :disabled="mutating" @click="importMistakes">
          {{ mutating === 'mistakes' ? '正在导入错词…' : '导入爱听写错词' }}
        </button>
        <label v-if="mode === 'import'" class="btn btn-secondary file-import" :class="{ 'is-disabled': !canPickImport }">
          <input class="sr-only" type="file" accept=".json,.csv,.txt,.tsv,application/json,text/plain,text/csv"
            aria-label="导入词表文件" :disabled="!canPickImport" @change="importFile">
          导入词表文件
        </label>
        <label v-if="mode === 'import'" class="btn btn-secondary file-import" :class="{ 'is-disabled': Boolean(mutating || loading) }">
          <input class="sr-only" type="file" accept=".json,application/json" aria-label="恢复学习进度"
            :disabled="Boolean(mutating || loading)" @change="prepareProgressRestore">
          恢复学习进度
        </label>
        <button v-if="mode === 'export'" class="btn btn-secondary" type="button" :disabled="loading || Boolean(loadError || mutating) || !canExportProgress"
          :title="canExportProgress ? undefined : '请选择有词条的本地词表'" @click="exportProgress">导出学习进度</button>
        <button v-if="mode === 'export'" class="btn btn-secondary" type="button" :disabled="loading || Boolean(loadError || mutating) || !scopedItems.length" @click="exportWordList">分享当前词表</button>
        <button v-if="mode === 'export'" class="btn btn-secondary" type="button" :disabled="loading || Boolean(loadError || mutating) || !rows.length" @click="exportWords">导出筛选结果</button>
      </section>

      <p v-if="actionError" class="inline-message inline-message-error" role="alert">{{ actionError }}</p>
      <p v-if="notice" class="inline-message inline-message-success" role="status">{{ notice }}</p>

      <details v-if="mode === 'import'" class="card manual-card">
        <summary>新建自定义词表</summary>
        <form class="manual-form" @submit.prevent="createList">
          <label>词表名称<input v-model.trim="listName" class="input" required maxlength="40" autocomplete="off"></label>
          <button class="btn btn-primary" type="submit" :disabled="Boolean(mutating || loading)">新建词表</button>
        </form>
      </details>

      <details v-if="mode === 'import'" class="card manual-card">
        <summary>手动添加单词</summary>
        <form class="manual-form" @submit.prevent="addWord">
          <label>单词<input v-model.trim="manualTerm" class="input" required maxlength="120" autocomplete="off"></label>
          <label>释义<input v-model.trim="manualMeaning" class="input" maxlength="800" autocomplete="off"></label>
          <button class="btn btn-primary" type="submit" :disabled="Boolean(mutating || loading)">{{ mutating === 'manual' ? '保存中…' : '添加' }}</button>
        </form>
      </details>

      <section class="card word-browser" aria-label="生词词表">
        <p v-if="mode !== 'browse'" class="section-meta">{{ mode === 'export' ? '选择要导出进度的词表。' : '选择导入或添加单词的目标词表。' }}</p>
        <header class="list-head">
          <div>
            <h3>{{ scopeTitle }} <span class="section-meta">{{ rows.length }} 词</span></h3>
            <p class="section-meta">已学习 {{ listStats.learned }} · 已掌握 {{ listStats.mastered }} · 待复习 {{ listStats.due }}</p>
          </div>
          <div v-if="mode === 'browse'" class="management-controls">
            <button class="btn btn-secondary btn-sm" type="button" :disabled="loading" @click="tool = 'core'">查看核心词库</button>
            <button class="btn btn-secondary btn-sm" type="button" @click="tool = 'synonym'">同义替换</button>
            <button class="btn btn-secondary btn-sm" type="button" :disabled="loading" @click="tool = 'reading-sources'">阅读生词来源</button>
            <button v-if="canEditScope && scopedItems.length" class="btn btn-ghost btn-sm" type="button"
              :disabled="Boolean(mutating)" @click="askClearList">清空当前词表</button>
            <button class="btn btn-primary" type="button" :disabled="loading || Boolean(loadError || mutating) || !canStudy" @click="emit('study', scopedItems, scopeTitle, studyListId)">学习当前词表</button>
          </div>
        </header>
        <div class="management-controls">
          <select v-model="scope" class="input" aria-label="选择词书" :disabled="Boolean(mutating)" @change="changeScope">
            <optgroup label="本地分类">
              <option v-for="entry in scopes" :key="entry.id" :value="entry.id">{{ entry.title }}（{{ listCounts[entry.id] }}）</option>
            </optgroup>
            <optgroup v-if="namedLists.length" label="我的词表">
              <option v-for="list in namedLists" :key="list.id" :value="list.id">{{ list.title }}（{{ listCounts[list.id] || 0 }}）</option>
            </optgroup>
            <optgroup v-if="books.length" label="已同步词书">
              <option v-for="book in books" :key="book.id" :value="'book:' + book.id">{{ book.title }}（{{ book.wordCount }}）</option>
            </optgroup>
          </select>
          <select v-if="bookId" v-model="unitId" class="input" aria-label="选择章节" :disabled="Boolean(mutating)" @change="changeUnit">
            <option value="">全部章节</option>
            <option v-for="unit in units" :key="unit.id" :value="unit.id">{{ unit.title }}（{{ unit.wordCount }}）</option>
          </select>
          <select v-if="mode !== 'import'" v-model="status" class="input" aria-label="复习状态" @change="page = 0">
            <option value="all">全部状态</option>
            <option value="due">待复习</option>
            <option value="fresh">新词</option>
            <option value="scheduled">学习中</option>
            <option value="mastered">已掌握</option>
          </select>
          <label v-if="mode !== 'import'" class="learned-toggle"><input v-model="learnedOnly" type="checkbox" @change="page = 0"> 只看已学</label>
          <input v-if="mode !== 'import'" v-model.trim="keyword" class="input management-search" type="search" aria-label="搜索单词或释义"
            placeholder="搜索单词或释义" @input="page = 0">
        </div>
        <div v-if="mode === 'browse' && selectedBook?.provider === 'idictation'" class="management-controls online-tools" aria-label="爱听写原站练习">
          <label>练习模式
            <select v-model.number="onlineMode" class="input">
              <option :value="1">听写</option><option :value="2">听音选义</option>
              <option :value="3">默写</option><option :value="4">看词选义</option>
            </select>
          </label>
          <label><input v-model="onlineResume" type="checkbox"> 继续原站进度</label>
          <button class="btn btn-secondary btn-sm" type="button" :disabled="loading || !unitId" @click="tool = 'training'">爱听写练习</button>
          <button class="btn btn-secondary btn-sm" type="button" :disabled="loading || !unitId" @click="tool = 'walkman'">随身听</button>
        </div>

        <p v-if="loading" role="status">正在加载词表…</p>
        <div v-else-if="loadError" role="alert">
          <p>{{ loadError }}</p>
          <button class="btn btn-secondary" type="button" @click="load">重试</button>
        </div>
        <p v-else-if="mode !== 'browse'" class="section-meta">当前词表共 {{ scopedItems.length }} 个单词。</p>
        <p v-else-if="!rows.length" role="status">{{ keyword ? '没有匹配的单词。' : '当前词表还没有生词。' }}</p>
        <div v-else class="list management-list">
          <article v-for="item in visibleRows" :key="item.id" class="list-row management-row" data-vocab-row>
            <div class="list-row-main">
              <strong class="management-term" data-vocab-term>{{ item.term }}</strong>
              <div class="list-row-meta">
                <span v-if="item.phonetic">{{ item.phonetic }}</span>
                <span v-if="item.partOfSpeech">{{ item.partOfSpeech }}</span>
                <span v-if="item.review?.lapses">遗忘 {{ item.review.lapses }} 次</span>
                <span v-if="spellingCount(item)">拼错 {{ spellingCount(item) }} 次</span>
              </div>
              <p v-if="item.definition">{{ item.definition }}</p>
              <div v-if="item.review" class="list-row-meta">
                <span>正确 {{ item.review.correctCount || 0 }} 次</span>
                <span v-if="reviewDate(item.review.lastReviewedAt)">上次复习 {{ reviewDate(item.review.lastReviewedAt) }}</span>
                <span v-if="reviewDate(item.review.dueAt)">下次复习 {{ reviewDate(item.review.dueAt) }}</span>
              </div>
              <p v-if="vocabNoteFor(notes, studyListId, item.id)" class="section-meta">{{ vocabNoteFor(notes, studyListId, item.id) }}</p>
              <p v-else-if="wordSource(item)" class="section-meta">来源 · {{ wordSource(item) }}</p>
            </div>
            <div class="list-row-trail">
              <WordPronunciation :term="item.term" />
              <button v-if="canEditWordDetails" class="btn btn-ghost btn-sm" type="button" :disabled="Boolean(mutating)"
                :aria-label="'编辑 ' + item.term" @click="openWordEditor(item)">编辑</button>
              <span class="tag" :class="studyWordStatus(item, masteryTarget, now) === 'due' ? 'tag-warning' : 'tag-neutral'">{{ statusLabel(item) }}</span>
              <select v-if="namedLists.some(list => !list.members.includes(item.id))" class="input list-assignment"
                :aria-label="'将 ' + item.term + ' 加入词表'" :disabled="Boolean(mutating)"
                @change="assignWord(item, $event)">
                <option value="">加入词表…</option>
                <option v-for="list in namedLists.filter(list => !list.members.includes(item.id))" :key="list.id" :value="list.id">{{ list.title }}</option>
              </select>
              <button v-if="canEditScope || scope === 'all'" class="btn btn-ghost btn-sm" type="button" :disabled="Boolean(mutating)"
                :aria-label="'移除 ' + item.term" @click="askRemove(item)">移除</button>
            </div>
          </article>
        </div>
        <nav v-if="mode === 'browse' && pageCount > 1" class="list-head" aria-label="词表分页">
          <button class="btn btn-secondary btn-sm" type="button" :disabled="page === 0" @click="page--">上一页</button>
          <span>{{ page + 1 }} / {{ pageCount }}</span>
          <button class="btn btn-secondary btn-sm" type="button" :disabled="page + 1 >= pageCount" @click="page++">下一页</button>
        </nav>
      </section>
    </template>

    <dialog ref="importDialog" class="card remove-dialog" aria-labelledby="vocab-import-title" @close="pendingImport = null"
      @cancel="mutating === 'apply-file' && $event.preventDefault()">
      <h3 id="vocab-import-title">导入词表</h3>
      <p>导入到「{{ pendingImport?.title }}」</p>
      <p>新增 {{ importCounts.added }} 条 · 更新 {{ importCounts.updated }} 条 · 无变化 {{ importCounts.unchanged }} 条</p>
      <p v-if="importError" class="inline-message inline-message-error" role="alert">{{ importError }}</p>
      <div class="management-controls">
        <button class="btn btn-secondary" type="button" :disabled="Boolean(mutating)" @click="importDialog?.close()">取消</button>
        <button class="btn btn-primary" type="button" :disabled="Boolean(mutating)" @click="applyVocabularyImport">确认导入</button>
      </div>
    </dialog>

    <dialog ref="editDialog" class="card remove-dialog" aria-labelledby="vocab-edit-title" @close="wordEdit = null">
      <form v-if="wordEdit" class="word-edit-form" @submit.prevent="saveWordEditor">
        <h3 id="vocab-edit-title">编辑 {{ wordEdit.term }}</h3>
        <p>词表「{{ wordEdit.title }}」</p>
        <label>释义<textarea v-model.trim="wordEdit.definition" class="input" rows="3" maxlength="800"></textarea></label>
        <label>例句<textarea v-model.trim="wordEdit.example" class="input" rows="2" maxlength="1200"></textarea></label>
        <label>音标<input v-model.trim="wordEdit.phonetic" class="input" maxlength="120"></label>
        <label>笔记<textarea v-model.trim="wordEdit.note" class="input" rows="3" maxlength="2000"></textarea></label>
        <p v-if="editError" class="inline-message inline-message-error" role="alert">{{ editError }}</p>
        <div class="management-controls">
          <button class="btn btn-secondary" type="button" :disabled="Boolean(mutating)" @click="editDialog?.close()">取消</button>
          <button class="btn btn-primary" type="submit" :disabled="Boolean(mutating)">保存</button>
        </div>
      </form>
    </dialog>

    <dialog ref="progressDialog" class="card remove-dialog" aria-labelledby="vocab-restore-title" @cancel="cancelProgressRestore">
      <h3 id="vocab-restore-title">恢复学习进度</h3>
      <template v-if="pendingProgress?.lists">
        <p>从原版备份合并 {{ pendingProgress.lists.length }} 个词表、{{ progressWordCount }} 条记录。</p>
        <p v-if="pendingProgress.updateExisting">备份中的词条会更新对应的资料和学习进度。备份列出的其他词表会按备份恢复。</p>
        <p v-else>已有学习进度会保留。</p>
        <p v-if="pendingProgress.readingImport">同时恢复 {{ pendingProgress.readingImport.document.reading.articles.length }} 篇阅读来源。未匹配的记录会保留，供之后重新匹配。</p>
      </template>
      <template v-else>
        <p>将用备份恢复「{{ progressTitle }}」的 {{ progressWordCount }} 条词汇和学习计划。</p>
        <p>该词表中与备份重合的单词会采用备份中的复习进度。</p>
      </template>
      <div class="management-controls">
        <button class="btn btn-secondary" type="button" @click="cancelProgressRestore">取消</button>
        <button class="btn btn-primary" type="button" @click="applyProgressRestore">确认恢复</button>
      </div>
    </dialog>

    <dialog ref="removeDialog" class="card remove-dialog" aria-labelledby="vocab-remove-title">
      <h3 id="vocab-remove-title">{{ removing?.clear ? '清空「' + removing.title + '」？' : '移除 ' + (removing?.term || '') + '？' }}</h3>
      <p v-if="removing?.captured">这会清除该词表内的学习进度。其他词表和原单词会保留。</p>
      <p v-else-if="removing?.clear">清空后，原单词和进度仍保存在全部生词里。</p>
      <p v-else-if="removing?.listId">此单词将从当前词表移除，仍可在全部生词中找到。</p>
      <p v-else>此单词和它的复习进度会从本地词库移除。</p>
      <div class="management-controls">
        <button class="btn btn-secondary" type="button" @click="removeDialog?.close()">取消</button>
        <button class="btn btn-danger" type="button" @click="removeWord">{{ removing?.clear ? '确认清空' : '确认移除' }}</button>
      </div>
    </dialog>
  </section>
</template>

<script setup>
import { computed, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { idictation } from '@/api/idictation.js'
import { listSettings, upsertSetting } from '@/api/settings-repository.js'
import { deleteVocab, listVocab, upsertVocab } from '@/api/enrichment-repository.js'
import { listBooks, listBookUnits, listBookWords, mergeVocabularyWordList, removeCapturedVocabItems, restoreVocabularyProgress } from '@/api/vocabulary-books.js'
import { downloadTextFile } from '@/modules/history/export.js'
import { readPreferenceStrict, useTauriPreferences } from '@/composables/useTauriPreferences.js'
import { loadVocabulary } from '../loadVocabulary.js'
import { accumulatedSpellingCount } from '../listeningSpelling.js'
import { hasReadingVocabBackup, prepareReadingVocabImport } from '../readingVocabBackup.js'
import { buildShareableWordList, buildVocabularyProgress, parseVocabularyImport, parseVocabularyProgress, stageVocabularyImport, vocabularyKey } from '../vocabFileIO.js'
import { readVocabNotes, saveVocabNote, vocabNoteFor } from '../vocabNotes.js'
import { vocabStudyPlanForList } from '../vocabStudyPlan.js'
import { VOCAB_CUSTOM_LISTS_KEY, VOCAB_STUDY_LISTS, bookStudyListId, builtInVocabulary, decodeBookStudyListId, loadCoreVocabularyIndex, loadCustomVocabLists, namedVocabulary, orderCoreVocabulary, orderRestoredVocabulary, scopedVocabularySettings, spellingEvidenceForList, studyListCounts, withStudyReviews, studyWordStatus, wordIsLearned, wordIsMastered } from '../vocabStudyLists.js'
import { sortVocabRows, vocabStatus } from '../vocabListView.js'
import CoreVocabularyCatalog from './CoreVocabularyCatalog.vue'
import WordPronunciation from './WordPronunciation.vue'
import ReadingVocabularySources from './ReadingVocabularySources.vue'
import VocabularyTraining from '../../../../../../plug/idictation/VocabularyTraining.vue'
import SynonymStudy from '../../../../../../plug/idictation/SynonymStudy.vue'
import VocabularyWalkman from '../../../../../../plug/idictation/VocabularyWalkman.vue'

const props = defineProps({
  mode: { type: String, default: 'browse' },
  initialListId: { type: String, default: 'default' },
  masteryCount: { type: Number, default: 4 },
  initialTool: { type: String, default: '' },
  initialImportFile: { type: File, default: null }
})
const modeTitle = computed(() => ({ browse: '查看词表', import: '导入词表', export: '导出进度' })[props.mode])
const emit = defineEmits(['close', 'changed', 'study', 'restored'])
const preferences = useTauriPreferences()
const managementTitle = ref(null)
const scopes = VOCAB_STUDY_LISTS
const PAGE_SIZE = 40
const allItems = ref([])
const coreOrder = ref(new Map())
const namedLists = ref([])
const listName = ref('')
const bookItems = ref([])
const books = ref([])
const units = ref([])
const initialBook = decodeBookStudyListId(props.initialListId)
const scope = ref(initialBook ? `book:${initialBook.bookId}` : props.initialListId)
const unitId = ref(initialBook?.unitId || '')
const tool = ref(props.initialTool === 'reading-sources' ? props.initialTool : '')
const onlineMode = ref(1)
const onlineResume = ref(true)
const status = defineModel('status', { type: String, default: 'all' })
const learnedOnly = defineModel('learnedOnly', { type: Boolean, default: false })
const keyword = defineModel('keyword', { type: String, default: '' })
const page = ref(0)
const now = ref(Date.now())
const notes = ref({})
const reviewStates = ref([])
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
const manualTerm = ref('')
const manualMeaning = ref('')
const importDialog = ref(null)
const pendingImport = ref(null)
const importError = ref('')
const importCounts = computed(() => (pendingImport.value?.batch || []).reduce((counts, row) => {
  counts[row.status]++
  return counts
}, { added: 0, updated: 0, unchanged: 0 }))
const editDialog = ref(null)
const wordEdit = ref(null)
const editError = ref('')
const progressDialog = ref(null)
const pendingProgress = ref(null)
const progressWordCount = computed(() => pendingProgress.value?.lists?.reduce((count, list) => count + list.words.length, 0)
  ?? pendingProgress.value?.words?.length ?? 0)
const progressTitle = computed(() => {
  const progress = pendingProgress.value
  if (!progress) return ''
  return progress.name || scopes.find(entry => entry.id === progress.listId)?.title || progress.listId
})
const removeDialog = ref(null)
const removing = ref(null)
let loadGeneration = 0
let mounted = true

const bookId = computed(() => scope.value.startsWith('book:') ? scope.value.slice(5) : '')
const selectedBook = computed(() => books.value.find(book => book.id === bookId.value))
const unitTitle = computed(() => units.value.find(unit => unit.id === unitId.value)?.title || '')
const studyListId = computed(() => bookId.value ? bookStudyListId(bookId.value, unitId.value) : scope.value)
const builtInList = computed(() => scopes.find(entry => entry.id === scope.value))
const namedList = computed(() => namedLists.value.find(list => list.id === scope.value))
const canEditScope = computed(() => Boolean(namedList.value || builtInList.value?.editable))
const canEditWordDetails = computed(() => Boolean(builtInList.value?.tag || namedList.value))
const canPickImport = computed(() => !mutating.value && !loading.value && !loadError.value)
const masteryTarget = computed(() => vocabStudyPlanForList({ ...plan.value, masteryCount: props.masteryCount }, studyListId.value).masteryCount)
const scopeTitle = computed(() => unitTitle.value || selectedBook.value?.title || namedList.value?.title || scopes.find(entry => entry.id === scope.value)?.title || '全部生词')
const listCounts = computed(() => studyListCounts(allItems.value, namedLists.value))
const listItems = computed(() => {
  if (bookId.value) return bookItems.value
  if (scope.value === 'all') return allItems.value
  if (namedList.value) return namedVocabulary(namedList.value, allItems.value)
  return builtInList.value ? builtInVocabulary(builtInList.value, allItems.value) : []
})
const scopedItems = computed(() => {
  const listId = studyListId.value
  const items = listId === 'default' ? orderCoreVocabulary(listItems.value, coreOrder.value) : listItems.value
  return orderRestoredVocabulary(withStudyReviews(items, listId, reviewStates.value, listContent.value, notes.value), restoredOrder.value, listId)
})
const scopedMetadata = computed(() => scopedVocabularySettings(progressMetadata.value, studyListId.value))
const rows = computed(() => {
  const ordered = scope.value === 'all' || bookId.value
    ? sortVocabRows(scopedItems.value, now.value)
    : scopedItems.value
  const filtered = ordered.filter(item => (!learnedOnly.value || wordIsLearned(item))
    && (status.value === 'all' || studyWordStatus(item, masteryTarget.value, now.value) === status.value))
  const query = keyword.value.toLowerCase()
  return query ? filtered.filter(item =>
    [item.term, item.definition, item.example, wordSource(item),
      vocabNoteFor(notes.value, studyListId.value, item.id)]
      .some(value => String(value || '').toLowerCase().includes(query))) : filtered
})
const listStats = computed(() => scopedItems.value.reduce((stats, item) => {
  if (wordIsLearned(item)) stats.learned++
  if (wordIsMastered(item, masteryTarget.value)) stats.mastered++
  if (studyWordStatus(item, masteryTarget.value, now.value) === 'due') stats.due++
  return stats
}, { learned: 0, mastered: 0, due: 0 }))

function statusLabel(item) {
  const labels = { due: '待复习', mastered: '已掌握', scheduled: '学习中', fresh: '未学习' }
  return labels[studyWordStatus(item, masteryTarget.value, now.value)]
}

function wordSource(item) {
  return scopedMetadata.value.get(item.id)?.source || item.sourceAssetId
}

const reviewDateFormat = new Intl.DateTimeFormat('zh-CN', { dateStyle: 'medium', timeStyle: 'short' })
function reviewDate(value) {
  const timestamp = Date.parse(value)
  return Number.isFinite(timestamp) ? reviewDateFormat.format(timestamp) : ''
}

function spellingCount(item) {
  const field = builtInList.value?.spellingField
  if (!field) return 0
  return accumulatedSpellingCount(spellingEvidence.value.get(item.id)?.[field], scopedMetadata.value.get(item.id)?.errorCount)
}
const canExportProgress = computed(() => scope.value !== 'all' && !bookId.value && scopedItems.value.length > 0)
const canStudy = computed(() => scopedItems.value.some(item => vocabStatus(item, now.value) !== 'scheduled'))
const pageCount = computed(() => Math.max(1, Math.ceil(rows.value.length / PAGE_SIZE)))
const visibleRows = computed(() => rows.value.slice(page.value * PAGE_SIZE, (page.value + 1) * PAGE_SIZE))
watch(pageCount, count => { if (page.value >= count) page.value = count - 1 })

onMounted(async () => {
  managementTitle.value?.focus()
  await load()
  if (mounted && props.initialImportFile) await stagePickedFile(props.initialImportFile)
})
onBeforeUnmount(() => { mounted = false; loadGeneration++ })

async function load() {
  const generation = ++loadGeneration
  const book = bookId.value
  const unit = unitId.value
  loading.value = true
  loadError.value = ''
  try {
    const [catalogue, personal, sections, scoped, savedLists, savedNotes, reviewSettings, contentSettings, orderSettings, spellingSettings, savedMetadata, savedPlan, lexiconOrder] = await Promise.all([
      listBooks(),
      loadVocabulary(async (limit, offset) => (await listVocab(limit, offset)).items),
      book ? listBookUnits(book) : [],
      book ? loadVocabulary((limit, offset) => listBookWords(book, unit, limit, offset)) : [],
      loadCustomVocabLists(),
      readVocabNotes(),
      listSettings('vocabulary-review'),
      listSettings('vocabulary-list-content'),
      listSettings('vocabulary-list-order'),
      listSettings('vocabulary-spelling'),
      listSettings('vocabulary-progress-metadata'),
      readPreferenceStrict('vocabulary-study-plan', {}),
      loadCoreVocabularyIndex()
    ])
    if (generation !== loadGeneration) return
    namedLists.value = savedLists
    if (!book && !scopes.some(entry => entry.id === scope.value) && !savedLists.some(entry => entry.id === scope.value)) {
      scope.value = 'default'
    }
    notes.value = savedNotes
    reviewStates.value = reviewSettings.items
    listContent.value = contentSettings.items
    restoredOrder.value = orderSettings.items
    spellingEvidence.value = new Map(spellingSettings.items.map(entry => [entry.key, entry.value]))
    progressMetadata.value = savedMetadata.items
    plan.value = savedPlan || {}
    books.value = catalogue || []
    units.value = sections || []
    allItems.value = personal
    coreOrder.value = lexiconOrder
    bookItems.value = scoped
    now.value = Date.now()
  } catch {
    if (generation === loadGeneration) loadError.value = '加载词表失败，请重试。'
  } finally {
    if (generation === loadGeneration) loading.value = false
  }
}

function resetFilters() {
  keyword.value = ''
  status.value = 'all'
  learnedOnly.value = false
  page.value = 0
}

function changeScope() {
  unitId.value = ''
  resetFilters()
  load()
}

function changeUnit() {
  resetFilters()
  load()
}

function closeCore() {
  tool.value = ''
  emit('changed')
  load()
}

function exit() {
  if (tool.value === 'core') emit('changed')
  emit('close')
}

function handleEscape(event) {
  if (event.defaultPrevented || event.target.closest('dialog[open]') || mutating.value) return
  event.preventDefault()
  exit()
}

function startMutation(action) {
  if (mutating.value) return false
  mutating.value = action
  actionError.value = ''
  notice.value = ''
  return true
}

async function notifyChanged() {
  if (!mounted) return
  emit('changed')
  await load()
}

async function refreshSourceItems() {
  emit('changed')
  try {
    const items = await loadVocabulary(async (limit, offset) => (await listVocab(limit, offset)).items)
    if (mounted) allItems.value = items
  } catch {
    if (mounted) actionError.value = '暂时无法刷新词表。'
  }
}

async function importMistakes() {
  if (!startMutation('mistakes')) return
  try {
    const result = await idictation.importMistakes()
    if (!mounted) return
    if (!result) {
      notice.value = '原站没有可导入的错词。'
      return
    }
    scope.value = 'book:' + result.bookId
    unitId.value = result.unitId
    resetFilters()
    notice.value = `已导入 ${result.imported} 条错词记录。`
    await notifyChanged()
  } catch (failure) {
    actionError.value = failure?.message || '错词导入失败，请重试。'
  } finally {
    mutating.value = ''
  }
}

async function persistLists(next) {
  await preferences.setDurable(VOCAB_CUSTOM_LISTS_KEY, next)
  namedLists.value = next
  emit('changed')
}

function setListMembership(listId, itemIds, included) {
  const selected = new Set(itemIds)
  const next = namedLists.value.map(list => {
    if (list.id !== listId) return list
    return {
      ...list,
      members: included ? [...new Set([...list.members, ...selected])] : list.members.filter(id => !selected.has(id))
    }
  })
  return persistLists(next)
}

async function createList() {
  const title = listName.value
  if (!title || !startMutation('new-list')) return
  try {
    if (namedLists.value.some(list => list.title.toLowerCase() === title.toLowerCase())) {
      actionError.value = '已有同名词表。'
      return
    }
    const id = `list:${crypto.randomUUID()}`
    await persistLists([...namedLists.value, { id, title, members: [] }])
    scope.value = id
    unitId.value = ''
    resetFilters()
    listName.value = ''
    notice.value = `已新建「${title}」。`
  } catch {
    actionError.value = '暂时无法新建词表，请重试。'
  } finally {
    mutating.value = ''
  }
}

async function assignWord(item, event) {
  const list = namedLists.value.find(list => list.id === event.target.value)
  event.target.value = ''
  if (!list || !startMutation('assign')) return
  try {
    await setListMembership(list.id, [item.id], true)
    notice.value = `已将 ${item.term} 加入「${list.title}」。`
  } catch {
    actionError.value = '暂时无法加入词表，请重试。'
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
    if (target) await setListMembership(listId, [item.id], true)
    scope.value = listId
    unitId.value = ''
    resetFilters()
    notice.value = `已保存 ${term}。`
    manualTerm.value = ''
    manualMeaning.value = ''
    await notifyChanged()
  } catch {
    actionError.value = '保存失败，请重试。'
  } finally {
    mutating.value = ''
  }
}

function askRemove(item) {
  removing.value = { ...item, listId: canEditScope.value ? studyListId.value : null, captured: Boolean(builtInList.value?.editable) }
  removeDialog.value?.showModal()
}

function askClearList() {
  if (!canEditScope.value) return
  removing.value = {
    clear: true,
    listId: studyListId.value,
    title: scopeTitle.value,
    members: namedList.value?.members,
    captured: Boolean(builtInList.value?.editable)
  }
  removeDialog.value?.showModal()
}

async function removeWord() {
  const item = removing.value
  if (!item || !startMutation('remove')) return
  removeDialog.value?.close()
  removing.value = null
  try {
    if (item.captured) {
      if (!await removeCapturedVocabItems(item.listId, item.clear ? null : item.id)) throw new Error('Vocabulary item absent')
      await notifyChanged()
    } else if (item.listId) {
      await setListMembership(item.listId, item.clear ? item.members : [item.id], false)
    } else {
      if (!await deleteVocab(item.id)) throw new Error('Vocabulary item absent')
      await notifyChanged()
    }
    notice.value = item.clear ? `已清空「${item.title}」。` : `已移除 ${item.term}。`
  } catch {
    actionError.value = '移除失败，请重试。'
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
    if (file.size > 16_000_000) throw new Error('文件超出 16 MB。')
    const { entries, progress, backup } = parseVocabularyImport(file.name, await file.text())
    if (!mounted) return
    if (progress) {
      showProgressRestore(progress, backup)
      return
    }
    if (!canEditWordDetails.value) throw new Error('请选择要导入的本地词表。')
    if (file.size > 2_000_000) throw new Error('词表文件超出 2 MB。')
    const batch = stageVocabularyImport(entries, allItems.value, scopedItems.value)
    importError.value = ''
    pendingImport.value = { listId: studyListId.value, title: scopeTitle.value, batch, entries: [...entries.values()] }
    importDialog.value?.showModal()
  } catch (failure) {
    actionError.value = failure instanceof SyntaxError ? 'JSON 词表格式无效。' : (failure?.message || '导入失败，请重试。')
  } finally {
    mutating.value = ''
  }
}

async function saveListContent(listId, patches) {
  if (!Object.keys(patches).length) return
  const { items } = await listSettings('vocabulary-list-content')
  const saved = items.find(entry => entry.key === listId)?.value || {}
  const next = { ...saved }
  for (const [id, patch] of Object.entries(patches)) {
    Object.defineProperty(next, id, { value: { ...saved[id], ...patch }, enumerable: true, configurable: true })
  }
  await upsertSetting('vocabulary-list-content', listId, next)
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
    notice.value = `已导入到「${title}」：新增 ${counts.added} 条，更新 ${counts.updated} 条。`
    await notifyChanged()
  } catch (failure) {
    importError.value = failure?.message || '未能导入词表，请重试。'
  } finally {
    mutating.value = ''
  }
}

function openWordEditor(item) {
  const listId = studyListId.value
  wordEdit.value = {
    id: item.id, term: item.term, title: scopeTitle.value, listId, original: item,
    definition: item.definition || '', example: item.example || '', phonetic: item.phonetic || '',
    note: vocabNoteFor(notes.value, listId, item.id)
  }
  editError.value = ''
  editDialog.value?.showModal()
}

async function saveWordEditor() {
  const edit = wordEdit.value
  if (!edit || !startMutation('edit')) return
  const { id, listId, term, definition, example, phonetic, note, original } = edit
  editError.value = ''
  try {
    const patch = Object.fromEntries(Object.entries({ definition, example, phonetic })
      .filter(([field, value]) => value !== (original[field] || ''))
      .map(([field, value]) => [field, value || null]))
    if (Object.keys(patch).length) await saveListContent(listId, { [id]: patch })
    if (note !== vocabNoteFor(notes.value, listId, id)) notes.value = await saveVocabNote(listId, id, note)
    editDialog.value?.close()
    notice.value = `已保存 ${term}。`
    await notifyChanged()
  } catch {
    editError.value = '暂时无法保存词条，请重试。'
  } finally {
    mutating.value = ''
  }
}

async function prepareProgressRestore(event) {
  const input = event.target
  const file = input.files?.[0]
  input.value = ''
  if (!file || !startMutation('read-progress')) return
  try {
    if (file.size > 16_000_000) throw new Error('进度备份超出 16 MB。')
    const text = await file.text()
    const progress = parseVocabularyProgress(text)
    if (mounted) showProgressRestore(progress, progress.lists ? JSON.parse(text.replace(/^\uFEFF/, '')) : null)
  } catch (failure) {
    actionError.value = failure instanceof SyntaxError ? '进度备份 JSON 无效。' : (failure.message || '无法读取进度备份。')
  } finally {
    mutating.value = ''
  }
}

function showProgressRestore(progress, backup) {
  if (backup && hasReadingVocabBackup(backup)) {
    progress.readingImport = { id: crypto.randomUUID(), ...prepareReadingVocabImport(backup) }
  }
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
    if (mounted) emit('restored', listId)
  } catch (failure) {
    actionError.value = failure?.message || '恢复失败，请重试。'
  } finally {
    mutating.value = ''
  }
}

async function exportProgress() {
  if (!startMutation('export-progress')) return
  try {
    const isSpelling = Boolean(builtInList.value?.spellingField)
    const items = isSpelling ? scopedItems.value.map(item => ({ ...item, definition: item.definition || '暂无中文释义' })) : scopedItems.value
    const listId = studyListId.value
    const title = scopeTitle.value
    const plan = vocabStudyPlanForList(await readPreferenceStrict('vocabulary-study-plan', {}), listId)
    const allNotes = await readVocabNotes()
    const notes = Object.fromEntries(items.map(item => [item.id, vocabNoteFor(allNotes, listId, item.id)]))
    const metadata = Object.fromEntries(items.map(item => {
      const saved = scopedMetadata.value.get(item.id)
      const evidence = spellingEvidenceForList(spellingEvidence.value.get(item.id), listId)
      if (!evidence) return [item.id, saved]
      return [item.id, { ...saved, examId: evidence.assetId ?? saved?.examId,
        questionId: evidence.entry?.questionId ?? saved?.questionId,
        userInput: evidence.entry?.userInput ?? saved?.userInput, errorCount: spellingCount(item) }]
    }))
    const progress = buildVocabularyProgress({ items, listId, title, plan, notes, metadata })
    downloadTextFile('ielts-vocabulary-progress.json', JSON.stringify(progress, null, 2), 'application/json')
    notice.value = '学习进度已导出。'
  } catch {
    actionError.value = '暂时无法导出学习进度，请重试。'
  } finally {
    mutating.value = ''
  }
}

function exportWords() {
  const words = rows.value.map(item => ({ word: item.term, meaning: item.definition, phonetic: item.phonetic, example: item.example }))
  downloadTextFile('ielts-vocabulary.json', JSON.stringify({ words }, null, 2), 'application/json')
}

function exportWordList() {
  const items = scopedItems.value.map(item => ({ ...item, freq: item.freq ?? scopedMetadata.value.get(item.id)?.freq }))
  const payload = buildShareableWordList(items, studyListId.value, scopeTitle.value)
  downloadTextFile('ielts-shareable-wordlist.json', JSON.stringify(payload, null, 2), 'application/json')
  notice.value = '可分享词表已导出。'
}
</script>

<style scoped>
.vocab-management { display: grid; gap: var(--anth-space-4); }
.management-head, .list-head, .management-controls, .management-tools {
  display: flex; align-items: center; flex-wrap: wrap; gap: var(--anth-space-2);
}
.management-head, .list-head { justify-content: space-between; }
.management-head h2, .list-head h3, .management-row p { margin: 0; }
.management-tools, .word-browser, .manual-card { padding: var(--anth-space-4); }
.word-browser { display: grid; gap: var(--anth-space-3); }
.list-head p { margin: .25rem 0 0; }
.learned-toggle { display: inline-flex; align-items: center; gap: .35rem; white-space: nowrap; }
.list-head .section-meta { margin-inline-start: .35rem; font-weight: normal; }
.management-controls .input { width: auto; max-width: 100%; }
.management-controls .management-search { flex: 1 1 12rem; }
.online-tools { padding-block: var(--anth-space-2); border-block-start: 1px solid var(--anth-rule); }
.manual-card summary { cursor: pointer; font-weight: 600; }
.manual-form { display: flex; flex-wrap: wrap; align-items: end; gap: var(--anth-space-2); margin-block-start: var(--anth-space-3); }
.manual-form label { display: grid; gap: .25rem; flex: 1 1 10rem; }
.management-row { grid-template-columns: minmax(0, 1fr) auto; }
.management-term { font-family: var(--anth-font-serif); }
.management-row p { overflow-wrap: anywhere; }
.management-row .list-row-trail { flex-wrap: wrap; justify-content: end; }
.management-row .list-assignment { width: auto; max-width: 12rem; min-height: 2rem; font-size: var(--anth-text-small-size); }
.file-import { cursor: pointer; }
.file-import:focus-within { outline: 2px solid var(--anth-accent); outline-offset: 2px; }
.file-import.is-disabled { opacity: .5; cursor: default; }
.remove-dialog { max-width: min(28rem, calc(100vw - 2rem)); }
.word-edit-form { display: grid; gap: var(--anth-space-2); }
.word-edit-form h3, .word-edit-form p { margin: 0; }
.word-edit-form label { display: grid; gap: .25rem; }
.remove-dialog::backdrop { background: #1f1d1a70; }
@media (max-width: 640px) {
  .management-row { grid-template-columns: 1fr; }
  .management-row .list-row-trail { justify-content: start; }
}
</style>
