<template>
  <div class="workspace vocabulary-workspace">
    <section class="vocabulary-page scroll-region">
      <header class="page-header vocabulary-header">
        <div class="page-header-top">
          <div class="vocabulary-head">
            <h1>{{ t('vocabulary.vocabulary') }}</h1>
            <p v-if="!managing && !wordsView && !loading && !error && learningMode === 'review'" class="section-meta">
              {{ currentStudyTitle }}<template v-if="studyPlan.notify"> · {{ counts.due }} {{ t('vocabulary.due-2') }}</template> · {{ counts.fresh }} {{ t('vocabulary.new-3') }} {{ masteredCount }} {{ t('vocabulary.mastered-2') }}
            </p>
          </div>
          <div v-if="!managing" class="page-header-actions">
            <button data-tour="vocabulary-settings" ref="settingsButton" class="btn btn-secondary" type="button" aria-haspopup="dialog"
              aria-controls="vocabulary-settings-dialog" :disabled="modeChangeDisabled()"
              @click="openSettings">{{ t('vocabulary.settings') }}</button>
          </div>
        </div>
      </header>

      <template v-if="managing">
        <p v-if="actionError" class="inline-message inline-message-error" role="alert">{{ actionError }}</p>
        <VocabularyTransferPanel ref="transferPanel" :initial-list-id="dataListId(studyListId)" :mode="managementMode" :mastery-count="globalPlan.masteryCount"
          :initial-import-file="initialImportFile" @close="returnToSettings" @changed="onWordsChanged" @restored="onProgressRestored" />
      </template>
      <VocabularyWordList v-else-if="wordsView" :mastery-count="globalPlan.masteryCount"
        :initial-inventory="loading ? startupInventory : undefined"
        :initial-preferences="loading ? startupWordListPreferences : undefined"
        :initial-tool="readingSourcesRequested ? 'reading-sources' : ''" @changed="onWordsChanged" @study="studySelection"
        @dictate="startDictationFromManagement" />

      <div v-show="!managing && !wordsView" class="vocabulary-study" :inert="adding">
        <p v-if="loading && !paraphraseOpen" class="section-meta" role="status">{{ t('vocabulary.preparing-today-s-words') }}</p>
        <section v-else-if="error && !paraphraseOpen" class="card vocabulary-state" role="alert">
          <h2>{{ t('vocabulary.could-not-load-vocabulary') }}</h2>
          <p class="inline-message inline-message-error">{{ error }}</p>
          <button class="btn btn-secondary" type="button" @click="initialize">{{ t('vocabulary.retry') }}</button>
        </section>
        <div v-else-if="!loading && !error" v-show="learningMode === 'review'" class="vocabulary-study__review">
          <KeepAlive :max="1">
            <VocabularySessionPanel
              v-if="learningMode === 'review' && hasReviewSession"
              ref="sessionPanel"
              :key="sessionKey"
              :items="sessionItems"
              :show-close="false"
              :active="studyInteractive && learningMode === 'review'"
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
          </KeepAlive>
          <section v-if="!hasReviewSession" class="card vocabulary-state">
            <h2>{{ studyItems.length ? t('vocabulary.no-words-due-for-review') : t('vocabulary.there-are-no-words-to-study-yet') }}</h2>
            <p v-if="studyItems.length">{{ t('vocabulary.previously-studied-words-will-return-when-they') }}</p>
            <button v-if="counts.fresh" class="btn btn-primary" type="button" :disabled="adding" @click="continueLearning">
              {{ adding ? t('vocabulary.preparing-new-words') : t('vocabulary.continue-with-new-words') }}
            </button>
            <label v-else-if="!studyItems.length" class="btn btn-primary">
              <input class="sr-only" type="file" accept=".json,.csv,.txt,.tsv,.xlsx" :aria-label="t('vocabulary.import-vocabulary-file-2')" @change="importFromEmptyList">
              {{ t('vocabulary.import-vocabulary-file') }}
            </label>
          </section>
          <div v-if="finished && sessionItems.length && !loading && !error && (counts.due || counts.fresh)" class="vocabulary-next">
            <button v-if="counts.due" class="btn btn-primary" type="button" :disabled="adding" @click="selectStudyList(studyListId, false)">
              {{ t('vocabulary.continue-review') }}{{ counts.due }}）
            </button>
            <button v-if="counts.fresh" :class="['btn', counts.due ? 'btn-secondary' : 'btn-primary']" type="button" :disabled="adding" @click="continueLearning">
              {{ t('vocabulary.continue-with-new-words') }}
            </button>
          </div>
        </div>
        <section v-if="!loading && !error && !managing && learningMode === 'dictation'" class="vocabulary-dictation">
          <div role="tablist" :aria-label="t('dictation.tabs-label')" class="tabs" @keydown="onTabKeydown">
            <button v-for="[tab, label] in dictationTabs" :key="tab" :id="`vocabulary-dictation-tab-${tab}`"
              :class="['tab', { 'is-active': dictationTab === tab }]" type="button" role="tab"
              :aria-selected="dictationTab === tab" :aria-controls="`vocabulary-dictation-panel-${tab}`"
              :tabindex="dictationTab === tab ? 0 : -1" @click="selectDictationTab(tab)">
              {{ label }}<span v-if="tab === 'mistakes' && openMistakeCount > 0" class="vocabulary-dictation__badge">{{ openMistakeCount }}</span>
            </button>
          </div>
          <div v-show="dictationTab === 'practice'" id="vocabulary-dictation-panel-practice" role="tabpanel"
            aria-labelledby="vocabulary-dictation-tab-practice">
            <VocabularyDictationPanel
              ref="dictationPanel" :active="studyInteractive" :suspended="dictationTab !== 'practice'"
              :items="libraryItems" :study-lists="studyLists"
              :active-list-id="studyListId" :requested-list="dictationListRequest"
              :requested-round="dictationRoundRequest"
              @list-request-consumed="consumeDictationListRequest"
              @round-request-consumed="consumeDictationRequest"
              @favorites-changed="customLists = $event"
            />
          </div>
          <div v-if="dictationTab === 'mistakes'" id="vocabulary-dictation-panel-mistakes" role="tabpanel"
            aria-labelledby="vocabulary-dictation-tab-mistakes">
            <DictationMistakeList :items="libraryItems" :study-lists="studyLists" :items-loaded="!loading"
              @start-round="startMistakeRound" @favorites-changed="customLists = $event"
              @go-practice="selectDictationTab('practice')" />
          </div>
          <div v-else-if="dictationTab === 'stats'" id="vocabulary-dictation-panel-stats" role="tabpanel"
            aria-labelledby="vocabulary-dictation-tab-stats">
            <DictationStatsPanel @open-mistakes="selectDictationTab('mistakes')" @start-review="startReviewFromStats" />
          </div>
        </section>
        <!-- A round in progress stays mounted (hidden, timer paused) until the learner comes back. -->
        <ParaphraseMode v-if="paraphraseOpen || paraphrasePanel?.inRound" v-show="paraphraseOpen" :key="paraphraseKey"
          ref="paraphrasePanel" :active="studyInteractive && paraphraseOpen" />
        <p v-if="actionError" class="inline-message inline-message-error" role="alert">{{ actionError }}</p>
      </div>
    </section>
    <Teleport to="#app > .app-shell" defer>
      <dialog id="vocabulary-settings-dialog" ref="settingsDialog" class="atlas-paper vocabulary-study-dialog"
        aria-labelledby="vocabulary-settings-title" @close="settingsVisible = false">
        <header class="vocabulary-study-dialog__head">
          <h2 id="vocabulary-settings-title">{{ t('vocabulary.vocabulary-settings') }}</h2>
          <button class="btn btn-ghost btn-sm" type="button" @click="settingsDialog?.close()">{{ t('vocabulary.close') }}</button>
        </header>
        <nav v-if="!settingsSection" class="vocabulary-settings-menu" :aria-label="t('vocabulary.vocabulary-settings-sections')">
          <button v-for="entry in settingsEntries" :key="entry.key" class="btn btn-secondary"
            type="button" @click="openSettingsSection(entry.key)">{{ entry.label }}</button>
        </nav>
        <template v-else>
          <button class="btn btn-ghost btn-sm" type="button" @click="settingsSection = ''">{{ t('vocabulary.back-to-settings') }}</button>
          <section v-if="settingsSection === 'switch'" class="vocabulary-settings-section" aria-labelledby="vocabulary-switch-title">
            <h3 id="vocabulary-switch-title">{{ t('vocabulary.switch-lists') }}</h3>
            <label class="field">
              <span class="field-label">{{ t('vocabulary.study-vocabulary') }}</span>
              <select :value="requestedListId || studyListId" class="input" :aria-label="t('vocabulary.switch-study-vocabulary')"
                :disabled="adding || sessionPanel?.hasPendingSaves" @change="changeStudyList">
                <option v-for="list in studyLists" :key="list.id" :value="list.id">{{ dictationListTitle(list) }}<template v-if="listCounts[list.id] != null">（{{ listCounts[list.id] }}）</template></option>
              </select>
            </label>
          </section>
          <section v-else-if="settingsSection === 'study'" class="vocabulary-settings-section" aria-labelledby="vocabulary-plan-title">
            <h3 id="vocabulary-plan-title">{{ t('vocabulary.study-plan') }}</h3>
            <form class="vocabulary-settings__form" @submit.prevent="saveStudyPlan">
              <label>{{ t('vocabulary.mode-when-opening-vocabulary') }}
                <select v-model="planDraft.defaultMode" class="input">
                  <option v-for="[mode, label] in learningModes.slice(0, 2)" :key="mode" :value="mode">{{ label }}</option>
                </select>
              </label>
              <label>{{ t('vocabulary.new-words-per-new-only-session') }} <input v-model.number="planDraft.newLimit" class="input" type="number" min="0" max="200" required /></label>
              <label>{{ t('vocabulary.maximum-due-words-per-round') }} <input v-model.number="planDraft.reviewLimit" class="input" type="number" min="1" max="300" required /></label>
              <label>{{ t('vocabulary.correct-answers-for-mastery') }} <input v-model.number="planDraft.masteryCount" class="input" type="number" min="1" max="10" required /></label>
              <label class="vocabulary-settings__checkbox"><input v-model="planDraft.notify" type="checkbox" /> {{ t('vocabulary.show-due-word-reminders') }}</label>
              <fieldset class="vocabulary-settings__keys">
                <legend>{{ t('vocabulary.recall-rating-shortcuts') }}</legend>
                <label v-for="[rating, label] in shortcutNames" :key="rating">{{ label }}
                  <input v-model.trim="planDraft.shortcuts[rating]" class="input" maxlength="1" required />
                </label>
              </fieldset>
              <button class="btn btn-secondary" type="submit" :disabled="planSaving">{{ t('vocabulary.save-study-plan') }}</button>
              <p v-if="planNotice" class="section-meta" role="status">{{ planNotice }}</p>
            </form>
          </section>
        </template>
        <p v-if="actionError" class="inline-message inline-message-error" role="alert">{{ actionError }}</p>
        <footer v-if="settingsSection === 'study' && learningMode === 'review'" class="vocabulary-study-dialog__actions">
          <button v-if="!preferNew && !finished && sessionItems.length && counts.fresh" class="btn btn-secondary" type="button"
            :disabled="adding || sessionPanel?.hasPendingSaves" @click="startFromSettings(true)">{{ t('vocabulary.new-words-only') }}</button>
          <button v-if="preferNew && !finished && counts.due" class="btn btn-secondary" type="button"
            :disabled="adding || sessionPanel?.hasPendingSaves" @click="startFromSettings(false)">{{ t('vocabulary.start-review') }}<template v-if="studyPlan.notify">（{{ counts.due }}）</template></button>
        </footer>
      </dialog>
    </Teleport>
  </div>
</template>

<script setup>
import { dictationListTitle } from '../modules/vocabulary/vocabDictationCore.js'
import { t } from '../i18n/index.js'
import { computed, nextTick, onBeforeUnmount, onMounted, ref, shallowRef, watch } from 'vue'
import { isNavigationFailure, NavigationFailureType, onBeforeRouteUpdate, useRoute, useRouter } from 'vue-router'
import { initializeCoreVocabulary, listVocabularyMetadata } from '@/api/vocabulary-books.js'
import { listSettings } from '@/api/settings-repository.js'
import {
  dataListId, loadCustomVocabLists, loadPersonalVocabulary, loadStudyVocabulary,
  orderRestoredVocabulary, scopedVocabularyMetadata, spellingEvidenceForList, studyListCounts,
  VOCAB_CUSTOM_LISTS_KEY, VOCAB_STUDY_LISTS, VOCAB_STUDY_PLAN_KEY as PLAN_KEY,
  VOCAB_WORDS_SCOPE_KEY, withListContent
} from '@/modules/vocabulary/vocabStudyLists.js'
import { reloadTauriPreferences, readPreferenceSnapshot, readPreferenceStrict, useTauriPreferences } from '@/composables/useTauriPreferences.js'
import { accumulatedSpellingCount } from '@/modules/vocabulary/listeningSpelling.js'
import { readVocabNotes, VOCAB_NOTES_KEY } from '@/modules/vocabulary/vocabNotes.js'
import { buildQueue, restoreSession } from '@/modules/vocabulary/vocabSessionCore.js'
import { normalizeVocabShortcuts } from '@/modules/vocabulary/vocabReviewShortcuts.js'
import { DEFAULT_VOCAB_STUDY_PLAN as defaultPlan, mergeVocabStudyPlanEdits, normalizeVocabStudyPlan, vocabStudyPlanForList } from '@/modules/vocabulary/vocabStudyPlan.js'
import { vocabCounts } from '@/modules/vocabulary/vocabListView.js'
import { createVocabularyListSwitch } from '@/modules/vocabulary/vocabListSwitch.js'
import VocabularyTransferPanel from '@/modules/vocabulary/components/VocabularyTransferPanel.vue'
import VocabularyWordList from '@/modules/vocabulary/components/VocabularyWordList.vue'
import VocabularySessionPanel from '@/modules/vocabulary/components/VocabularySessionPanel.vue'
import VocabularyDictationPanel from '@/modules/vocabulary/components/VocabularyDictationPanel.vue'
import DictationMistakeList from '@/modules/vocabulary/mistakes/DictationMistakeList.vue'
import DictationStatsPanel from '@/modules/vocabulary/dictation-stats/DictationStatsPanel.vue'
import ParaphraseMode from '@/modules/vocabulary/paraphrase/ParaphraseMode.vue'
import { lanHides } from '@/utils/lan-mode.js'
import { listVocabDictationMistakes } from '@/api/vocab-dictation-repository.js'
import { useDeviceSyncRefresh } from '@/composables/useDeviceSyncRefresh.js'
import { useDraftLeaveGuard } from '@/modules/reading-unified/composables/useDraftLeaveGuard.js'

const dailyStudy = () => t('vocabulary.today-s-study')
const ACTIVE_LIST_KEY = 'vocabulary-active-list'
const DICTATION_TAB_KEY = 'vocabulary-dictation-tab'
const SESSION_KEY_PREFIX = 'vocabulary-session:'
const STUDY_KEYS = [PLAN_KEY, ACTIVE_LIST_KEY, DICTATION_TAB_KEY, VOCAB_CUSTOM_LISTS_KEY]
const preferences = useTauriPreferences([])
const route = useRoute()
const router = useRouter()
const readingSourcesRequested = computed(() => route.query.readingSources === '1')
const wordsView = computed(() => route.query.view === 'words' || readingSourcesRequested.value)
const shortcutNames = computed(() => [['easy', t('vocabulary.easy')], ['good', t('vocabulary.good')], ['hard', t('vocabulary.hard')], ['wrong', t('vocabulary.again')]])
const learningModes = computed(() => [
  ['review', t('vocabulary.review')], ['dictation', t('vocabulary.dictation')],
  ...(lanHides('expressions') ? [] : [['paraphrase', t('expressions.pairs')]])
])
const paraphrasePanel = ref(null)
const learningMode = ref(requestedMode() ?? 'review')
// Paraphrase pairs read their own bank, never the vocabulary list.
const paraphraseOpen = computed(() => learningMode.value === 'paraphrase')
const paraphraseKey = ref(0)
const dictationPanel = ref(null)
const dictationListRequest = shallowRef(null)
const dictationRoundRequest = shallowRef(null)
const DICTATION_TABS = ['practice', 'mistakes', 'stats']
const dictationTabs = computed(() => [
  ['practice', t('dictation.tab-practice')], ['mistakes', t('dictation.tab-mistakes')], ['stats', t('dictation.tab-stats')]
])
const dictationTab = ref('practice')
const openMistakeCount = ref(0)
// Only the independent paraphrase bank can open before the study controls are ready.
function modeChangeDisabled(target) {
  return (loading.value && target !== 'paraphrase') || adding.value
    || Boolean(sessionPanel.value?.hasPendingSaves || dictationPanel.value?.hasPendingSaves || paraphrasePanel.value?.hasPendingSaves)
}
const savedStudyPlan = ref(defaultPlan)
const globalPlan = computed(() => normalizeVocabStudyPlan(savedStudyPlan.value))
const planDraft = ref({ ...defaultPlan, shortcuts: { ...defaultPlan.shortcuts } })
let planBaseline = defaultPlan
const planSaving = ref(false)
const planNotice = ref('')
const sessionItems = ref([])
const sessionPanel = ref(null)
const sessionSnapshot = shallowRef(null)
const hasReviewSession = computed(() => Boolean(sessionItems.value.length || sessionSnapshot.value?.pending?.length))
const settingsButton = ref(null)
const settingsDialog = ref(null)
const settingsVisible = ref(false)
const settingsSection = ref('')
const managementMode = ref('import')
const settingsEntries = [
  { key: 'switch', get label() { return t('vocabulary.switch-lists') } },
  { key: 'import', get label() { return t('vocabulary.import-word-list') } },
  { key: 'export', get label() { return t('vocabulary.export-progress') } },
  { key: 'study', get label() { return t('vocabulary.study-settings') } }
]

function openSettings() {
  settingsSection.value = ''
  settingsDialog.value?.showModal()
  settingsVisible.value = Boolean(settingsDialog.value?.open)
}

function openSettingsSection(section) {
  if (['import', 'export'].includes(section)) {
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
const preferNew = ref(false)
const studyItems = ref([])
const studyListId = ref('default')
const studyPlan = computed(() => vocabStudyPlanForList(savedStudyPlan.value, studyListId.value))
const requestedListId = ref('')
const initialImportFile = ref(null)
const customLists = ref([])
// Lists another device changed show up without leaving the page.
useDeviceSyncRefresh(async () => { customLists.value = await loadCustomVocabLists() }, { busy: () => managing.value })
const libraryItems = ref([])
const listCounts = computed(() => studyListCounts(libraryItems.value, customLists.value))
const studyLists = computed(() => {
  const lists = [...VOCAB_STUDY_LISTS, ...customLists.value]
  if (!lists.some(list => list.id === studyListId.value)) lists.push({ id: studyListId.value, title: studyTitle.value })
  return lists
})
// Quick filters answer and keep notes under the list they are based on.
const reviewListId = computed(() => dataListId(studyListId.value) === 'all' ? null : dataListId(studyListId.value))
const sessionKey = ref(0)
const studyTitle = ref('')
const currentStudyTitle = computed(() => {
  if (!studyTitle.value) return dailyStudy()
  const list = studyLists.value.find(entry => entry.id === studyListId.value)
  return dictationListTitle(list) || studyTitle.value
})
const managing = ref(false)
const transferPanel = ref(null)
const finished = ref(false)
const loading = ref(true)
const adding = ref(false)
const studyInteractive = computed(() => !managing.value && !wordsView.value && !adding.value && !settingsVisible.value)
const error = ref('')
const actionError = ref('')
let alive = true
let loadGeneration = 0
let refreshOnClose = false
let pendingListSwitches = 0
let snapshotWrites = Promise.resolve()
const failedSnapshots = new Map()

const counts = computed(() => vocabCounts(studyItems.value, Date.now()))
const masteredCount = computed(() => studyItems.value.filter(item =>
  (item.review?.correctCount ?? 0) >= studyPlan.value.masteryCount).length)

// A direct visit to the word list mounts the queue and the list together.
// Both need the inventory after seeding. Never cache it across later edits.
let startupRead
let startupPreferenceRead
function startupWordListPreferences() {
  startupPreferenceRead ??= readPreferenceSnapshot([...STUDY_KEYS, VOCAB_WORDS_SCOPE_KEY, VOCAB_NOTES_KEY])
  return startupPreferenceRead
}

function startupInventory() {
  if (!loading.value) return error.value ? undefined : libraryItems.value
  startupRead ??= initializeCoreVocabulary().then(loadPersonalVocabulary)
  return startupRead
}

async function refreshItems(read = loadPersonalVocabulary) {
  const generation = ++loadGeneration
  const rows = await read()
  if (!alive || generation !== loadGeneration) return null
  libraryItems.value = rows
  return rows
}

// Round snapshots: one durable key per study list, written through a single
// promise chain so an older step can never overwrite a newer one.
function writeSnapshot(value, listId = studyListId.value) {
  const key = SESSION_KEY_PREFIX + listId
  snapshotWrites = snapshotWrites
    .then(async () => {
      try {
        await preferences.setDurable(key, value)
        failedSnapshots.delete(listId)
      } catch (failure) {
        failedSnapshots.set(listId, value)
        actionError.value = t('vocabulary.could-not-save-review-progress')
        console.error(actionError.value, failure)
      }
    })
}

useDraftLeaveGuard(async () => {
  const dictationSaved = await dictationPanel.value?.flushSnapshot()
  let pending
  do {
    pending = snapshotWrites
    await pending
  } while (pending !== snapshotWrites)
  for (const [listId, value] of failedSnapshots) writeSnapshot(value, listId)
  await snapshotWrites
  return dictationSaved !== false && failedSnapshots.size === 0
}, () => false)

function saveSnapshot(payload) {
  writeSnapshot({ ...payload, preferNew: preferNew.value })
}

async function readSnapshot(listId) {
  await snapshotWrites
  const saved = await readPreferenceStrict(SESSION_KEY_PREFIX + listId, null)
  return saved && typeof saved === 'object' ? saved : null
}

function beginSession({ items: rows, title }, snapshot = null, newOnly = snapshot?.preferNew === true) {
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
}

async function resumeSession(selection) {
  const snapshot = await readSnapshot(selection.listId)
  if (!alive) return
  beginSession(selection, snapshot)
}

async function loadStudyList(listId, rows, lists, sharedPreferences) {
  const selected = await loadStudyVocabulary(listId, rows, lists)
  if (selected.listId === 'all') return selected
  const [{ items: content }, { items: order }, metadataRows, notes] = await Promise.all([
    listSettings('vocabulary-list-content'), listSettings('vocabulary-list-order'),
    listVocabularyMetadata(),
    dataListId(selected.listId) === 'reading-highlights' ? readVocabNotes(sharedPreferences) : {}
  ])
  const metadata = scopedVocabularyMetadata(metadataRows, selected.listId)
  const reviewed = orderRestoredVocabulary(withListContent(selected.items, selected.listId, content, notes), order, selected.listId)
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
    const withWordList = wordsView.value
    const [rows, prefs] = await Promise.all([
      refreshItems(startupInventory), withWordList ? startupWordListPreferences() : readPreferenceSnapshot(STUDY_KEYS)
    ])
    const lists = await loadCustomVocabLists(prefs)
    if (!alive || !rows) return
    const savedList = prefs.get(ACTIVE_LIST_KEY)
    const savedTab = prefs.get(DICTATION_TAB_KEY)
    savedStudyPlan.value = prefs.get(PLAN_KEY) ?? defaultPlan
    learningMode.value = requestedMode() ?? globalPlan.value.defaultMode
    syncModeUrl()
    dictationTab.value = route.query.mode !== 'dictation' && DICTATION_TABS.includes(savedTab) ? savedTab : 'practice'
    if (managing.value) resetPlanDraft()
    const requested = typeof savedList === 'string' && savedList ? savedList : 'default'
    customLists.value = lists
    const selection = await loadStudyList(requested, rows, lists, withWordList ? prefs : undefined)
    if (!alive) return
    if (selection.listId !== requested) await preferences.setDurable(ACTIVE_LIST_KEY, selection.listId)
    if (!alive) return
    studyListId.value = selection.listId
    await resumeSession(selection)
  } catch (loadError) {
    console.error(t('vocabulary.could-not-load-vocabulary-progress'), loadError)
    if (alive) error.value = t('vocabulary.retry-loading-local-learning-progress')
  } finally {
    startupRead = undefined
    startupPreferenceRead = undefined
    if (alive) loading.value = false
    // After a failed load the address is left alone, so a retry reads the saved default.
    if (!error.value) syncModeUrl()
  }
}

function applyUpdatedItem(item) {
  if (!item) return
  studyItems.value = studyItems.value.map(row => row.id === item.id ? item : row)
}

function requestedMode(query = route.query) {
  return learningModes.value.some(([id]) => id === query.mode) ? query.mode : null
}

// The mode an address asks for. The word list keeps the current mode, and a
// bare /vocabulary waits for the saved default while that is still loading.
function targetMode(query) {
  if (query.view === 'words' || query.readingSources === '1') return null
  return requestedMode(query) ?? (loading.value ? null : globalPlan.value.defaultMode)
}

function applyMode(mode) {
  if (learningMode.value === mode) return
  dictationListRequest.value = null
  learningMode.value = mode
  if (mode === 'dictation') void refreshMistakeCount()
}

// Bare or unavailable addresses take the resolved mode, so the sub-nav matches.
function syncModeUrl() {
  if (!alive || route.name !== 'Vocabulary' || wordsView.value || requestedMode() === learningMode.value) return
  void router.replace({ name: 'Vocabulary', query: { ...route.query, mode: learningMode.value } })
}

// Returns false when the switch was refused.
async function openMode(mode) {
  if (modeChangeDisabled(mode)) return false
  const failure = await router.push({ name: 'Vocabulary', query: { mode } })
  if (failure && !isNavigationFailure(failure, NavigationFailureType.duplicated)) return false
  applyMode(mode)
  return true
}

// Sub-nav links and history moves change the mode through the address. Refuse
// the ones that cannot happen now, so address and view never drift apart.
onBeforeRouteUpdate(async to => {
  // Leaving import/export this way closes it, unless it is still writing.
  if (managing.value) {
    if (transferPanel.value?.isMutating()) return false
    await returnToStudy()
  }
  const mode = targetMode(to.query)
  if (!mode || mode === learningMode.value) return true
  if (modeChangeDisabled(mode)) return false
  return !dictationPanel.value || dictationPanel.value.flushSnapshot()
})

async function studySelection(_rows, _title, listId) {
  if (!listId || modeChangeDisabled()) return
  if (await selectStudyList(listId)) {
    refreshOnClose = false
    await openMode('review')
  }
}

async function refreshMistakeCount() {
  try {
    const rows = await listVocabDictationMistakes()
    if (alive) openMistakeCount.value = rows.length
  } catch {
    // The badge is a hint; the mistake book itself reports load failures.
  }
}

function selectDictationTab(tab) {
  if (!DICTATION_TABS.includes(tab) || dictationTab.value === tab) return
  dictationTab.value = tab
  preferences.set(DICTATION_TAB_KEY, tab)
  void refreshMistakeCount()
}

function onTabKeydown(event) {
  const step = { ArrowRight: 1, ArrowLeft: -1 }[event.key]
  const edge = { Home: 0, End: DICTATION_TABS.length - 1 }[event.key]
  if (!step && edge === undefined) return
  event.preventDefault()
  const at = DICTATION_TABS.indexOf(dictationTab.value)
  const next = DICTATION_TABS[edge ?? (at + step + DICTATION_TABS.length) % DICTATION_TABS.length]
  selectDictationTab(next)
  void nextTick(() => document.getElementById(`vocabulary-dictation-tab-${next}`)?.focus())
}

function startMistakeRound({ itemIds, mode, title }) {
  dictationRoundRequest.value = { itemIds, mode, title }
  selectDictationTab('practice')
}

function consumeDictationRequest(request) {
  if (dictationRoundRequest.value === request) dictationRoundRequest.value = null
}

function consumeDictationListRequest(request) {
  if (dictationListRequest.value === request) dictationListRequest.value = null
}

async function startReviewFromStats() {
  if (modeChangeDisabled()) return
  if (await selectStudyList('all', false)) await openMode('review')
}

async function startDictationFromManagement(list) {
  if (!list?.id || !await openMode('dictation')) return
  if (list.words?.length) {
    dictationListRequest.value = null
    dictationRoundRequest.value = { items: list.words, itemIds: list.words.map(item => item.id),
      listId: list.id === 'all' ? null : list.id, title: list.title, mode: 'dictation', includeKnown: list.includeKnown }
  } else {
    dictationRoundRequest.value = null
    dictationListRequest.value = list
  }
  dictationTab.value = 'practice'
}

async function selectStudyList(listId, newOnly) {
  if (loading.value || sessionPanel.value?.hasPendingSaves) return false
  pendingListSwitches++
  adding.value = true
  actionError.value = ''
  try {
    const selection = await switchStudyList(listId)
    if (!selection) {
      if (alive) actionError.value = t('vocabulary.this-word-list-is-unavailable')
      return false
    }
    if (!alive) return false
    studyListId.value = selection.listId
    customLists.value = selection.lists
    actionError.value = ''
    if (newOnly === undefined || selection.snapshot?.pending?.length) {
      beginSession(selection, selection.snapshot)
    } else {
      writeSnapshot(null, selection.listId)
      beginSession(selection, null, newOnly)
    }
    return true
  } catch {
    actionError.value = t('vocabulary.could-not-switch-vocabulary-lists-try-again')
    return false
  } finally {
    adding.value = --pendingListSwitches > 0
  }
}

const switchStudyList = createVocabularyListSwitch(async listId => {
  if (!alive) return null
  const [rows, lists] = await Promise.all([refreshItems(), loadCustomVocabLists()])
  if (!rows || !alive) return null
  const [selection, snapshot] = await Promise.all([loadStudyList(listId, rows, lists), readSnapshot(listId)])
  return alive ? { ...selection, lists, snapshot } : null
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

async function openManagement() {
  if (dictationPanel.value && !await dictationPanel.value.flushSnapshot()) return
  settingsDialog.value?.close()
  initialImportFile.value = null
  resetPlanDraft()
  planNotice.value = ''
  managing.value = true
}

async function saveStudyPlan() {
  if (planSaving.value) return
  if (!normalizeVocabShortcuts(planDraft.value.shortcuts)) {
    planNotice.value = t('vocabulary.use-a-different-letter-or-number-for')
    return
  }
  planSaving.value = true
  try {
    const saved = await readPreferenceStrict(PLAN_KEY, defaultPlan, { refresh: true })
    const next = mergeVocabStudyPlanEdits(saved, planBaseline, planDraft.value)
    await preferences.setDurable(PLAN_KEY, next)
    savedStudyPlan.value = next
    resetPlanDraft()
    if (!sessionItems.value.length) refreshOnClose = true
    planNotice.value = t('vocabulary.saved-your-default-mode-will-open-the')
  } catch {
    planNotice.value = t('vocabulary.could-not-save-try-again-2')
  } finally {
    planSaving.value = false
  }
}

function onWordsChanged() {
  refreshOnClose = true
}

// Word edits made in the list view reach the study queue when the learner comes back.
async function refreshStudyQueue() {
  if (!refreshOnClose) return
  refreshOnClose = false
  try {
    const [rows, lists] = await Promise.all([refreshItems(), loadCustomVocabLists()])
    if (!rows) return
    const selection = await loadStudyList(studyListId.value, rows, lists)
    customLists.value = lists
    const changedList = selection.listId !== studyListId.value
    if (changedList) {
      await preferences.setDurable(ACTIVE_LIST_KEY, selection.listId)
      studyListId.value = selection.listId
    }
    const refreshed = new Map(selection.items.map(row => [row.id, row]))
    const knownReviewIds = sessionPanel.value?.queuedIds ?? sessionItems.value.map(item => item.id)
    const removedFromQueue = knownReviewIds.some(id => !refreshed.has(id))
    if (finished.value && !changedList) {
      beginSession(selection)
    } else if (changedList || !sessionItems.value.length || removedFromQueue) {
      await resumeSession(selection)
    } else {
      studyItems.value = selection.items
      sessionItems.value = sessionItems.value.map(row => refreshed.get(row.id)).filter(Boolean)
    }
  } catch {
    actionError.value = t('vocabulary.could-not-refresh-the-study-queue')
  }
}

async function returnToStudy() {
  await refreshStudyQueue()
  managing.value = false
  await nextTick()
  settingsButton.value?.focus({ preventScroll: true })
}

// The router view is reused when only the query changes, so follow it.
watch(() => [route.query.mode, route.query.view, route.query.readingSources], () => {
  if (route.name !== 'Vocabulary') return
  const mode = targetMode(route.query)
  if (!mode) return
  applyMode(mode)
  syncModeUrl()
})

watch(wordsView, view => { if (!view) void refreshStudyQueue() })

async function onProgressRestored() {
  try {
    await reloadTauriPreferences()
    // A kept paraphrase round would save over the restored progress.
    paraphraseKey.value++
    managing.value = false
    refreshOnClose = false
    await initialize()
  } catch {
    actionError.value = t('vocabulary.progress-restored-reopen-vocabulary-to-load-it')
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

onMounted(() => { void initialize(); void refreshMistakeCount() })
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
.vocabulary-study > :is(.vocabulary-state, p),
.vocabulary-study__review > .vocabulary-state { width: min(100%, 52rem); margin-inline: auto; }
.vocabulary-dictation { display: grid; gap: var(--anth-space-5, 1.25rem); }
.vocabulary-dictation__badge {
  display: inline-block;
  min-width: 1.25rem;
  margin-inline-start: var(--anth-space-2);
  padding: 0 var(--anth-space-1);
  border-radius: 999px;
  background: var(--anth-rule);
  color: var(--anth-ink);
  font-size: 0.75rem;
  line-height: 1.25rem;
  text-align: center;
}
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

@media (max-width: 1100px), (max-height: 800px) {
  .vocabulary-page { gap: var(--anth-space-2); }
  /* The word list's sub-nav already names the page: its settings button shares the scope row. */
  .vocabulary-page:has(.vwords__head) { position: relative; gap: 0; }
  .vocabulary-page:has(.vwords__head) > .vocabulary-header { position: absolute; z-index: 1; top: 0; right: 0; margin: 0; }
  .vocabulary-page:has(.vwords__head) .vocabulary-head { position: absolute; width: 1px; height: 1px; overflow: hidden; clip-path: inset(50%); }
}
</style>
