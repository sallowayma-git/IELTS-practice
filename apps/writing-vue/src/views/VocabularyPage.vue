<template>
  <div class="workspace vocabulary-workspace">
    <section class="vocabulary-page scroll-region">
      <header class="page-header vocabulary-header">
        <div class="page-header-top">
          <div class="vocabulary-head">
            <h1>生词本</h1>
            <p v-if="!managing && !loading && !error" class="section-meta">
              {{ studyTitle }}<template v-if="studyPlan.notify"> · {{ counts.due }} 待复习</template> · {{ counts.fresh }} 新词 · {{ masteredCount }} 已掌握
            </p>
          </div>
          <div v-if="!managing" class="page-header-actions">
            <button ref="settingsButton" class="btn btn-secondary" type="button" aria-haspopup="dialog"
              aria-controls="vocabulary-settings-dialog" :disabled="loading || adding || sessionPanel?.hasPendingSaves"
              @click="openSettings">设置</button>
          </div>
        </div>
      </header>

      <template v-if="managing">
        <p v-if="actionError" class="inline-message inline-message-error" role="alert">{{ actionError }}</p>
        <VocabularyManagementPanel :initial-list-id="studyListId" :mode="managementMode" :mastery-count="globalPlan.masteryCount"
          :initial-tool="readingSourcesRequested ? 'reading-sources' : ''" :initial-import-file="initialImportFile"
          v-model:keyword="managementKeyword" v-model:learned-only="managementLearnedOnly" v-model:status="managementStatus"
          @close="returnToSettings" @changed="onManagementChanged" @study="studySelection" @restored="onProgressRestored" />
      </template>

      <div v-show="!managing" class="vocabulary-study" :inert="adding">
        <p v-if="loading" class="section-meta" role="status">正在准备今天的单词…</p>
        <section v-else-if="error" class="card vocabulary-state" role="alert">
          <h2>暂时无法读取生词</h2>
          <p>{{ error }}</p>
          <button class="btn btn-secondary" type="button" @click="initialize">重试</button>
        </section>
        <VocabularySessionPanel
          v-else-if="sessionItems.length"
          ref="sessionPanel"
          :key="sessionKey"
          :items="sessionItems"
          :show-close="false"
          :active="!managing && !adding"
          :list-id="reviewListId"
          :prefer-new="preferNew"
          :shortcuts="studyPlan.shortcuts"
          :new-limit="studyPlan.newLimit"
          :review-limit="studyPlan.reviewLimit"
          :snapshot="sessionSnapshot"
          @snapshot="saveSnapshot"
          @updated="applyUpdatedItem"
          @finished="finishStudy"
        />
        <section v-else class="card vocabulary-state">
          <h2>{{ studyItems.length ? '当前没有待复习的单词' : '还没有要学的单词' }}</h2>
          <p v-if="studyItems.length">已学过的词会在下次到期时自动进入复习。</p>
          <button v-if="counts.fresh" class="btn btn-primary" type="button" :disabled="adding" @click="continueLearning">
            {{ adding ? '正在准备新词…' : '继续学新词' }}
          </button>
          <label v-else-if="!studyItems.length" class="btn btn-primary">
            <input class="sr-only" type="file" accept=".json,.csv,.txt,.tsv" aria-label="导入生词文件" @change="importFromEmptyList">
            导入词表文件
          </label>
        </section>
        <div v-if="finished && sessionItems.length && !loading && !error && (counts.due || counts.fresh)" class="vocabulary-next">
          <button v-if="counts.due" class="btn btn-primary" type="button" :disabled="adding" @click="selectStudyList(studyListId)">
            继续复习（{{ counts.due }}）
          </button>
          <button v-if="counts.fresh" :class="['btn', counts.due ? 'btn-secondary' : 'btn-primary']" type="button" :disabled="adding" @click="continueLearning">
            继续学新词
          </button>
        </div>
        <p v-if="actionError" class="inline-message inline-message-error" role="alert">{{ actionError }}</p>
      </div>
    </section>
    <Teleport to="body">
      <dialog id="vocabulary-settings-dialog" ref="settingsDialog" class="atlas-paper vocabulary-study-dialog"
        aria-labelledby="vocabulary-settings-title">
        <header class="vocabulary-study-dialog__head">
          <h2 id="vocabulary-settings-title">生词本设置</h2>
          <button class="btn btn-ghost btn-sm" type="button" @click="settingsDialog?.close()">关闭</button>
        </header>
        <nav v-if="!settingsSection" class="vocabulary-settings-menu" aria-label="生词本设置分类">
          <button v-for="entry in settingsEntries" :key="entry.key" class="btn btn-secondary"
            type="button" @click="openSettingsSection(entry.key)">{{ entry.label }}</button>
        </nav>
        <template v-else>
          <button class="btn btn-ghost btn-sm" type="button" @click="settingsSection = ''">返回设置</button>
          <section v-if="settingsSection === 'switch'" class="vocabulary-settings-section" aria-labelledby="vocabulary-switch-title">
            <h3 id="vocabulary-switch-title">切换词表</h3>
            <label class="field">
              <span class="field-label">学习词库</span>
              <select :value="requestedListId || studyListId" class="input" aria-label="切换学习词库"
                :disabled="adding || sessionPanel?.hasPendingSaves" @change="changeStudyList">
                <option v-for="list in studyLists" :key="list.id" :value="list.id">{{ list.title }}<template v-if="listCounts[list.id] != null">（{{ listCounts[list.id] }}）</template></option>
              </select>
            </label>
          </section>
          <section v-else-if="settingsSection === 'study'" class="vocabulary-settings-section" aria-labelledby="vocabulary-plan-title">
            <h3 id="vocabulary-plan-title">学习计划</h3>
            <form class="vocabulary-settings__form" @submit.prevent="saveStudyPlan">
              <label>单独学习新词时的数量 <input v-model.number="planDraft.newLimit" class="input" type="number" min="0" max="200" required /></label>
              <label>每轮到期复习上限 <input v-model.number="planDraft.reviewLimit" class="input" type="number" min="1" max="300" required /></label>
              <label>掌握所需正确次数 <input v-model.number="planDraft.masteryCount" class="input" type="number" min="1" max="10" required /></label>
              <label class="vocabulary-settings__checkbox"><input v-model="planDraft.notify" type="checkbox" /> 显示到期词提醒</label>
              <fieldset class="vocabulary-settings__keys">
                <legend>回忆评分快捷键</legend>
                <label v-for="[rating, label] in shortcutNames" :key="rating">{{ label }}
                  <input v-model.trim="planDraft.shortcuts[rating]" class="input" maxlength="1" required />
                </label>
              </fieldset>
              <button class="btn btn-secondary" type="submit" :disabled="planSaving">保存学习计划</button>
              <p v-if="planNotice" class="section-meta" role="status">{{ planNotice }}</p>
            </form>
          </section>
        </template>
        <p v-if="actionError" class="inline-message inline-message-error" role="alert">{{ actionError }}</p>
        <footer v-if="settingsSection === 'study'" class="vocabulary-study-dialog__actions">
          <button v-if="!preferNew && !finished && sessionItems.length && counts.fresh" class="btn btn-secondary" type="button"
            :disabled="adding || sessionPanel?.hasPendingSaves" @click="startFromSettings(true)">只学新词</button>
          <button v-if="preferNew && !finished && counts.due" class="btn btn-secondary" type="button"
            :disabled="adding || sessionPanel?.hasPendingSaves" @click="startFromSettings(false)">开始复习<template v-if="studyPlan.notify">（{{ counts.due }}）</template></button>
        </footer>
      </dialog>
    </Teleport>
  </div>
</template>

<script setup>
import { computed, nextTick, onBeforeUnmount, onMounted, ref, shallowRef } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import { initializeCoreVocabulary, listVocabularyMetadata, listVocabularyReviews } from '@/api/vocabulary-books.js'
import { listSettings } from '@/api/settings-repository.js'
import { loadCustomVocabLists, loadStudyVocabulary, orderRestoredVocabulary, scopedVocabularyMetadata, spellingEvidenceForList, studyListCounts, VOCAB_STUDY_LISTS, withStudyReviews } from '@/modules/vocabulary/vocabStudyLists.js'
import { listVocab } from '@/api/enrichment-repository.js'
import { reloadTauriPreferences, readPreferenceStrict, useTauriPreferences } from '@/composables/useTauriPreferences.js'
import { loadVocabulary } from '@/modules/vocabulary/loadVocabulary.js'
import { accumulatedSpellingCount } from '@/modules/vocabulary/listeningSpelling.js'
import { readVocabNotes } from '@/modules/vocabulary/vocabNotes.js'
import { buildQueue, restoreSession } from '@/modules/vocabulary/vocabSessionCore.js'
import { normalizeVocabShortcuts } from '@/modules/vocabulary/vocabReviewShortcuts.js'
import { DEFAULT_VOCAB_STUDY_PLAN as defaultPlan, mergeVocabStudyPlanEdits, normalizeVocabStudyPlan, vocabStudyPlanForList } from '@/modules/vocabulary/vocabStudyPlan.js'
import { vocabCounts } from '@/modules/vocabulary/vocabListView.js'
import { createVocabularyListSwitch } from '@/modules/vocabulary/vocabListSwitch.js'
import VocabularyManagementPanel from '@/modules/vocabulary/components/VocabularyManagementPanel.vue'
import VocabularySessionPanel from '@/modules/vocabulary/components/VocabularySessionPanel.vue'

const DAILY_STUDY = '今日学习'
const ACTIVE_LIST_KEY = 'vocabulary-active-list'
const PLAN_KEY = 'vocabulary-study-plan'
const SESSION_KEY_PREFIX = 'vocabulary-session:'
const preferences = useTauriPreferences()
const route = useRoute()
const router = useRouter()
const readingSourcesRequested = computed(() => route.query.readingSources === '1')
const shortcutNames = [['easy', '很熟'], ['good', '认识'], ['hard', '模糊'], ['wrong', '不认识']]
const savedStudyPlan = ref(defaultPlan)
const globalPlan = computed(() => normalizeVocabStudyPlan(savedStudyPlan.value))
const planDraft = ref({ ...defaultPlan, shortcuts: { ...defaultPlan.shortcuts } })
let planBaseline = defaultPlan
const planSaving = ref(false)
const planNotice = ref('')
const sessionItems = ref([])
const sessionPanel = ref(null)
const sessionSnapshot = shallowRef(null)
const settingsButton = ref(null)
const settingsDialog = ref(null)
const settingsSection = ref('')
const managementMode = ref('browse')
const settingsEntries = [
  { key: 'switch', label: '切换词表' },
  { key: 'browse', label: '查看词表' },
  { key: 'import', label: '导入词表' },
  { key: 'export', label: '导出进度' },
  { key: 'study', label: '学习设置' }
]

function openSettings() {
  settingsSection.value = ''
  settingsDialog.value?.showModal()
}

function openSettingsSection(section) {
  if (['browse', 'import', 'export'].includes(section)) {
    managementMode.value = section
    openManagement()
    return
  }
  if (section === 'study') {
    resetPlanDraft()
    planNotice.value = ''
  }
  settingsSection.value = section
}

async function returnToSettings() {
  await returnToStudy()
  openSettings()
}
const managementKeyword = ref('')
const managementLearnedOnly = ref(false)
const managementStatus = ref('all')
const preferNew = ref(false)
const studyItems = ref([])
const studyListId = ref('default')
const studyPlan = computed(() => vocabStudyPlanForList(savedStudyPlan.value, studyListId.value))
const requestedListId = ref('')
const initialImportFile = ref(null)
const customLists = ref([])
const libraryItems = ref([])
const listCounts = computed(() => studyListCounts(libraryItems.value, customLists.value))
const studyLists = computed(() => {
  const lists = [...VOCAB_STUDY_LISTS, ...customLists.value]
  if (!lists.some(list => list.id === studyListId.value)) lists.push({ id: studyListId.value, title: studyTitle.value })
  return lists
})
const reviewListId = computed(() => studyListId.value === 'all' ? null : studyListId.value)
const sessionKey = ref(0)
const studyTitle = ref(DAILY_STUDY)
const managing = ref(readingSourcesRequested.value)
const finished = ref(false)
const loading = ref(true)
const adding = ref(false)
const error = ref('')
const actionError = ref('')
let alive = true
let loadGeneration = 0
let refreshOnClose = false
let pendingListSwitches = 0
let snapshotWrites = Promise.resolve()

const counts = computed(() => vocabCounts(studyItems.value, Date.now()))
const masteredCount = computed(() => studyItems.value.filter(item =>
  (item.review?.correctCount ?? 0) >= studyPlan.value.masteryCount).length)

async function refreshItems() {
  const generation = ++loadGeneration
  const rows = await loadVocabulary(async (limit, offset) => (await listVocab(limit, offset)).items, 500)
  if (!alive || generation !== loadGeneration) return null
  libraryItems.value = rows
  return rows
}

// Round snapshots: one durable key per study list, written through a single
// promise chain so an older step can never overwrite a newer one.
function writeSnapshot(value, listId = studyListId.value) {
  const key = SESSION_KEY_PREFIX + listId
  snapshotWrites = snapshotWrites
    .then(() => preferences.setDurable(key, value))
    .catch(writeError => console.error('保存复习进度失败:', writeError))
}

function saveSnapshot(payload) {
  writeSnapshot({ ...payload, preferNew: preferNew.value })
}

async function readSnapshot(listId) {
  await snapshotWrites
  const saved = await readPreferenceStrict(SESSION_KEY_PREFIX + listId, null)
  return saved && typeof saved === 'object' ? saved : null
}

// A new round (snapshot === null) overwrites whatever the list had saved.
function beginSession(rows, title = DAILY_STUDY, newOnly = false, snapshot = null) {
  studyItems.value = rows
  const { due, fresh } = buildQueue(rows, Date.now())
  const hasQueue = newOnly ? fresh.length : due.length || fresh.length
  preferNew.value = newOnly
  sessionSnapshot.value = snapshot
  const mounts = hasQueue || restoreSession(snapshot, rows, {}) !== null || snapshot?.pending?.length > 0
  sessionItems.value = mounts ? rows : []
  studyTitle.value = title
  finished.value = false
  sessionKey.value++
  if (!snapshot) writeSnapshot(null)
}

async function resumeSession(selection) {
  const snapshot = await readSnapshot(studyListId.value)
  if (!alive) return
  beginSession(selection.items, selection.title, snapshot?.preferNew === true, snapshot)
}

async function loadStudyList(listId, rows) {
  const selected = await loadStudyVocabulary(listId, rows)
  if (selected.listId === 'all') return selected
  const [states, { items: content }, { items: order }, metadataRows, notes] = await Promise.all([
    listVocabularyReviews(), listSettings('vocabulary-list-content'), listSettings('vocabulary-list-order'),
    listVocabularyMetadata(),
    selected.listId === 'reading-highlights' ? readVocabNotes() : {}
  ])
  const metadata = scopedVocabularyMetadata(metadataRows, selected.listId)
  const reviewed = orderRestoredVocabulary(withStudyReviews(selected.items, selected.listId, states, content, notes), order, selected.listId)
    .map(item => {
      const source = metadata.get(item.id)?.source
      return source ? { ...item, restoredSource: source } : item
    })
  if (!VOCAB_STUDY_LISTS.some(list => list.id === selected.listId && list.spellingField)) {
    return { ...selected, items: reviewed }
  }
  const { items: evidenceRows } = await listSettings('vocabulary-spelling')
  const evidence = new Map(evidenceRows.map(row => [row.key, row.value]))
  const items = reviewed.map(item => {
    const known = spellingEvidenceForList(evidence.get(item.id), selected.listId)
    const imported = metadata.get(item.id)
    return { ...item, spelling: {
      assetId: known?.assetId ?? imported?.examId,
      userInput: known?.entry?.userInput ?? imported?.userInput,
      questionId: known?.entry?.questionId ?? imported?.questionId,
      count: accumulatedSpellingCount(known?.count, imported?.errorCount)
    } }
  })
  return { ...selected, items }
}

async function initialize() {
  loading.value = true
  error.value = ''
  try {
    await initializeCoreVocabulary()
    const [rows, savedPlan, savedList, lists] = await Promise.all([
      refreshItems(), readPreferenceStrict(PLAN_KEY, defaultPlan),
      readPreferenceStrict(ACTIVE_LIST_KEY, 'default'), loadCustomVocabLists()
    ])
    if (!alive || !rows) return
    savedStudyPlan.value = savedPlan
    if (managing.value) resetPlanDraft()
    const requested = typeof savedList === 'string' && savedList ? savedList : 'default'
    customLists.value = lists
    const selection = await loadStudyList(requested, rows)
    if (!alive) return
    if (selection.listId !== requested) await preferences.setDurable(ACTIVE_LIST_KEY, selection.listId)
    if (!alive) return
    studyListId.value = selection.listId
    await resumeSession(selection)
  } catch (loadError) {
    console.error('加载生词学习进度失败:', loadError)
    if (alive) error.value = '请重试加载本地学习进度。'
  } finally {
    if (alive) loading.value = false
  }
}

function applyUpdatedItem(item) {
  if (!item) return
  studyItems.value = studyItems.value.map(row => row.id === item.id ? item : row)
}

async function studySelection(_rows, _title, listId) {
  if (!listId) return
  if (await selectStudyList(listId)) {
    refreshOnClose = false
    managing.value = false
  }
}

async function selectStudyList(listId, newOnly = false) {
  if (loading.value || sessionPanel.value?.hasPendingSaves) return false
  pendingListSwitches++
  adding.value = true
  actionError.value = ''
  try {
    const selection = await switchStudyList(listId)
    if (!selection) {
      if (alive) actionError.value = '该词表已不可用。'
      return false
    }
    if (!alive) return false
    studyListId.value = selection.listId
    customLists.value = selection.lists
    actionError.value = ''
    beginSession(selection.items, selection.title, newOnly)
    return true
  } catch {
    actionError.value = '暂时无法切换词库，请重试。'
    return false
  } finally {
    adding.value = --pendingListSwitches > 0
  }
}

const switchStudyList = createVocabularyListSwitch(async listId => {
  if (!alive) return null
  const rows = await refreshItems()
  if (!rows || !alive) return null
  const [selection, lists] = await Promise.all([loadStudyList(listId, rows), loadCustomVocabLists()])
  return alive ? { ...selection, lists } : null
}, listId => preferences.setDurable(ACTIVE_LIST_KEY, listId))

async function changeStudyList(event) {
  const select = event.target
  const listId = select.value
  requestedListId.value = listId
  await selectStudyList(listId)
  if (!adding.value && alive) {
    requestedListId.value = ''
    select.value = studyListId.value
  }
}

function importFromEmptyList(event) {
  const input = event.target
  const file = input.files?.[0]
  input.value = ''
  if (file) {
    managementMode.value = 'import'
    openManagement()
    initialImportFile.value = file
  }
}

function resetPlanDraft() {
  planBaseline = globalPlan.value
  planDraft.value = { ...planBaseline, shortcuts: { ...planBaseline.shortcuts } }
}

function openManagement() {
  settingsDialog.value?.close()
  initialImportFile.value = null
  resetPlanDraft()
  planNotice.value = ''
  managing.value = true
}

async function saveStudyPlan() {
  if (planSaving.value) return
  if (!normalizeVocabShortcuts(planDraft.value.shortcuts)) {
    planNotice.value = '每个评分请用不同的字母或数字，F 留给查看释义。'
    return
  }
  planSaving.value = true
  try {
    const saved = await readPreferenceStrict(PLAN_KEY, defaultPlan)
    const next = mergeVocabStudyPlanEdits(saved, planBaseline, planDraft.value)
    await preferences.setDurable(PLAN_KEY, next)
    savedStudyPlan.value = next
    resetPlanDraft()
    if (!sessionItems.value.length) refreshOnClose = true
    planNotice.value = '已保存。下一轮将按新的学习上限安排。'
  } catch {
    planNotice.value = '暂时无法保存，请重试。'
  } finally {
    planSaving.value = false
  }
}

function onManagementChanged() {
  refreshOnClose = true
}

async function returnToStudy() {
  if (refreshOnClose) {
    try {
      const rows = await refreshItems()
      if (!rows) return
      const selection = await loadStudyList(studyListId.value, rows)
      customLists.value = await loadCustomVocabLists()
      const changedList = selection.listId !== studyListId.value
      if (changedList) {
        await preferences.setDurable(ACTIVE_LIST_KEY, selection.listId)
        studyListId.value = selection.listId
      }
      const refreshed = new Map(selection.items.map(row => [row.id, row]))
      const removedFromQueue = sessionPanel.value?.queuedIds.some(id => !refreshed.has(id))
      if (finished.value) {
        beginSession(selection.items, selection.title)
      } else if (changedList || !sessionItems.value.length || removedFromQueue) {
        await resumeSession(selection)
      } else {
        studyItems.value = selection.items
        sessionItems.value = sessionItems.value.map(row => refreshed.get(row.id)).filter(Boolean)
      }
    } catch {
      actionError.value = '暂时无法刷新学习队列。'
    }
  }
  refreshOnClose = false
  managing.value = false
  if (readingSourcesRequested.value) await router.replace({ name: 'Vocabulary' })
  await nextTick()
  settingsButton.value?.focus({ preventScroll: true })
}

async function onProgressRestored() {
  try {
    await reloadTauriPreferences()
    managing.value = false
    refreshOnClose = false
    await initialize()
  } catch {
    actionError.value = '进度已恢复，请重新打开生词页加载。'
  }
}

async function continueLearning() {
  await selectStudyList(studyListId.value, true)
}

async function startFromSettings(newOnly) {
  if (await selectStudyList(studyListId.value, newOnly)) settingsDialog.value?.close()
}

function finishStudy() {
  finished.value = true
  sessionSnapshot.value = null
  writeSnapshot(null)
  if (route.query.from === 'more') void router.push({ path: '/', query: { view: 'more' } })
}

onMounted(initialize)
onBeforeUnmount(() => { alive = false; loadGeneration++ })
</script>

<style scoped>
.workspace.vocabulary-workspace { grid-template-rows: minmax(0, 1fr); }
.vocabulary-page {
  display: flex;
  flex-direction: column;
  gap: var(--anth-space-5);
  min-width: 0;
  padding-bottom: var(--anth-space-8);
}
.vocabulary-header { margin-bottom: 0; }
.vocabulary-head { display: grid; gap: var(--anth-space-1); }
.vocabulary-head :is(h1, p) { margin: 0; }
.vocabulary-study { width: 100%; }
.vocabulary-study > :is(.vocabulary-state, p) { width: min(100%, 52rem); margin-inline: auto; }
.vocabulary-state { display: grid; justify-items: center; text-align: center; gap: var(--anth-space-3); }
.vocabulary-state :is(h2, p) { margin: 0; }
.vocabulary-settings-menu { display: grid; gap: var(--anth-space-3); }
.vocabulary-settings-menu .btn { justify-content: flex-start; }
.vocabulary-settings-section { display: grid; gap: var(--anth-space-3); margin-top: var(--anth-space-4); }
.vocabulary-settings-section h3 { margin: 0; }
.vocabulary-settings__form { display: flex; flex-wrap: wrap; align-items: end; gap: var(--anth-space-3); margin-top: var(--anth-space-3); }
.vocabulary-settings__form label { display: grid; gap: var(--anth-space-1); }
.vocabulary-settings__form .input { width: 9rem; }
.vocabulary-settings__form .vocabulary-settings__checkbox { display: inline-flex; align-items: center; }
.vocabulary-settings__keys { display: flex; flex-wrap: wrap; gap: var(--anth-space-2); min-width: 0; }
.vocabulary-settings__keys .input { width: 3rem; text-align: center; }
.vocabulary-next { display: flex; justify-content: center; gap: var(--anth-space-2); margin-top: var(--anth-space-4); }
.vocabulary-study-dialog {
  width: min(30rem, calc(100vw - 2rem));
  min-height: 0;
  max-height: calc(100dvh - 2rem);
  margin: auto;
  padding: var(--anth-space-6);
  overflow: auto;
  border: var(--border-width-thin) solid var(--border-ink);
  border-radius: var(--anth-radius-dialog);
  background: var(--anth-surface-raised);
  box-shadow: var(--anth-shadow-lg);
}
.vocabulary-study-dialog::backdrop { background: rgb(30 24 17 / 40%); }
.vocabulary-study-dialog__head, .vocabulary-study-dialog__actions {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: var(--anth-space-2);
}
.vocabulary-study-dialog__head { justify-content: space-between; margin-bottom: var(--anth-space-4); }
.vocabulary-study-dialog__head h2 { margin: 0; }
.vocabulary-study-dialog__actions { justify-content: flex-end; margin-top: var(--anth-space-5); }
</style>
