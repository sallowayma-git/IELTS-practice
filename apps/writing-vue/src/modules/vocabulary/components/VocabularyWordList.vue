<template>
  <section class="vwords" aria-labelledby="vwords-title" @keydown.esc="handleEscape">
    <h2 id="vwords-title" class="sr-only">{{ t('vocabulary.word-lists') }}</h2>

    <CoreVocabularyCatalog v-if="tool === 'core'" :personal="lib.allItems" @close="closeCore" />
    <VocabularyTraining v-else-if="tool === 'training'" :book-id="lib.bookId" :unit-id="lib.unitId"
      :mode="onlineMode" :resume="onlineResume" :title="lib.unitTitle" @close="tool = ''" />
    <VocabularyWalkman v-else-if="tool === 'walkman'" :book-id="lib.bookId" :unit-id="lib.unitId"
      :title="lib.unitTitle" @close="tool = ''" />
    <SynonymStudy v-else-if="tool === 'synonym'" @close="tool = ''" />
    <WordbookCards v-else-if="cardRound" :key="cardRound.id" v-bind="cardRound"
      ref="cardsPanel" :marking="Boolean(lib.mutating)" @mark-pronunciation="lib.markPronunciation"
      @changed="cardsChanged = true" @close="closeCards" />
    <WordbookStory v-else-if="storyTerms" :terms="storyTerms" @close="storyTerms = null" />
    <WordbookMistakeList v-else-if="mistakeBookOpen" :title="lib.scopeTitle" :list-id="lib.dataId" :words="lib.scopedItems"
      @retry="practiceMistakes" @close="mistakeBookOpen = false" />
    <SynonymMatch v-else-if="matchRound" :pairs="matchRound" @close="matchRound = null" />
    <ReadingVocabularySources v-else-if="tool === 'reading-sources' && !lib.loading && !lib.loadError"
      :items="lib.allItems" @close="tool = ''" @changed="lib.refreshSourceItems" />
    <p v-else-if="tool === 'reading-sources' && lib.loading" class="section-meta" role="status">{{ t('vocabulary.loading-reading-vocabulary') }}</p>
    <p v-else-if="tool === 'reading-sources'" class="inline-message inline-message-error" role="alert">{{ lib.loadError }}</p>

    <template v-else>
      <header class="vwords__head">
        <div class="vwords__scope">
          <div class="segmented" role="group" :aria-label="t('vocabulary.scope-label')">
            <button v-for="entry in VOCAB_VIEW_SCOPES" :key="entry.id" type="button"
              class="segmented-item" :aria-pressed="lib.scope === entry.id"
              :disabled="Boolean(lib.mutating)" @click="lib.chooseScope(entry.id)">{{ entry.title }}</button>
          </div>
          <VocabularyScopeSelect :lib="lib" :placeholder="t('vocabulary.scope-other')" :exclude="['reading-highlights']"
            @choose="lib.chooseScope" @unit="lib.chooseUnit" />
        </div>
        <div class="vwords__actions">
          <button class="btn btn-primary" type="button" :disabled="lib.loading || Boolean(lib.loadError || lib.mutating) || !lib.canStudy"
            @click="emit('study', lib.scopedItems, lib.scopeTitle, lib.studyListId)">{{ t('vocabulary.study-these-words') }}</button>
          <VocabularyMoreMenu :items="menuItems" @pick="pickMenu" />
        </div>
      </header>

      <p v-if="lib.actionError" class="inline-message inline-message-error" role="alert">{{ lib.actionError }}</p>
      <p v-if="lib.notice" class="inline-message inline-message-success" role="status">{{ lib.notice }}</p>

      <div class="vwords__overview">
      <MemoryOverview noun="word" :reviews="lib.scopedReviews" :active-bin="lib.bin" @select-bin="lib.bin = $event" />
      </div>

      <div class="vwords__filters">
        <input v-model.trim="lib.keyword" class="input vwords__search" type="search" :aria-label="t('vocabulary.search-for-a-word-or-definition')"
          :placeholder="t('vocabulary.search-for-a-word-or-definition')" @input="lib.page = 0">
        <button v-if="compact" class="btn btn-secondary vwords__filter-toggle" type="button" data-vocab-filters aria-controls="vwords-filter-panel"
          :aria-expanded="filtersOpen ? 'true' : 'false'" @click="filtersOpen = !filtersOpen">
          {{ t('vocabulary.group-filter') }}<template v-if="activeFilters">（{{ activeFilters }}）</template>
        </button>
        <div v-show="!compact || filtersOpen" id="vwords-filter-panel" class="vwords__panel">
        <select v-model="lib.sortBy" class="input" :aria-label="t('vocabulary.sort-label')">
          <option value="">{{ t('vocabulary.default-order') }}</option>
          <option value="due">{{ t('vocabulary.sort-due') }}</option>
          <option value="lapses">{{ t('vocabulary.sort-lapses') }}</option>
          <option value="term">{{ t('vocabulary.alphabetical') }}</option>
          <option value="importance">{{ t('vocabulary.importance') }}</option>
          <option value="mistakes">{{ t('vocabulary.order-by-dictation-mistakes') }}</option>
        </select>
        <span class="section-meta">{{ lib.rows.length }} {{ t('vocabulary.words-2') }}</span>
        <div ref="filterSlot" class="vwords__slot"></div>
        </div>
      </div>

      <details v-if="!lib.loading && !lib.loadError" class="wordbook-controls">
        <summary>{{ t('vocabulary.tools-and-filters') }}</summary>
        <Teleport :to="filterSlot" :disabled="!compact || !filterSlot">
        <section class="vwords__group" aria-labelledby="vwords-group-filter">
          <h3 id="vwords-group-filter" class="field-label">{{ t('vocabulary.group-filter') }}</h3>
          <div class="vwords__tools">
            <select v-model="lib.importance" class="input" :aria-label="t('vocabulary.importance')">
              <option value="all">{{ t('vocabulary.all-importance') }}</option>
              <option v-for="level in [3, 2, 1, 0]" :key="level" :value="level">{{ level }}</option>
            </select>
            <select v-model="lib.risk" class="input" :aria-label="t('vocabulary.risk-filter')">
              <option value="">{{ t('vocabulary.all-risk') }}</option>
              <option value="pronunciationRisk">{{ t('vocabulary.pronunciation-risk') }}</option>
              <option value="spellingRisk">{{ t('vocabulary.spelling-risk') }}</option>
              <option value="mistakes">{{ t('vocabulary.only-dictation-mistakes') }}</option>
            </select>
            <input v-if="lib.risk === 'mistakes'" v-model.number="lib.minimumMisses" class="input word-importance" type="number"
              min="1" :aria-label="t('vocabulary.minimum-mistakes')">
            <select v-if="lib.topics.length" v-model="lib.topic" class="input" :aria-label="t('vocabulary.word-topic')">
              <option value="">{{ t('vocabulary.all-topics') }}</option>
              <option v-for="name in lib.topics" :key="name">{{ name }}</option>
            </select>
            <select v-model="lib.practiceScope" class="input" :aria-label="t('vocabulary.practice-scope')">
              <option value="filtered">{{ t('vocabulary.filtered-words') }}</option>
              <option value="from-page">{{ t('vocabulary.from-current-page') }}</option>
              <option value="page">{{ t('vocabulary.current-page') }}</option>
              <option value="picked">{{ t('vocabulary.picked-words', { count: lib.picked.size }) }}</option>
            </select>
          </div>
        </section>
        </Teleport>
        <section class="vwords__group" aria-labelledby="vwords-group-practice">
          <h3 id="vwords-group-practice" class="field-label">{{ t('vocabulary.group-practice') }}</h3>
          <div class="vwords__tools">
            <button v-for="mode in ['browse', 'recognition', 'copy', 'pronunciation']" :key="mode" class="btn btn-secondary btn-sm" type="button"
              :disabled="!lib.practiceRows.length || Boolean(lib.mutating)" @click="startCards(mode)">{{ t(CARD_LABELS[mode]) }}</button>
            <button class="btn btn-secondary btn-sm" type="button" :disabled="!lib.practiceRows.length || Boolean(lib.mutating)" @click="startScopedDictation">{{ t('vocabulary.dictate-selection') }}</button>
            <button class="btn btn-secondary btn-sm" type="button" :disabled="lib.practiceRows.length < 2 || Boolean(lib.mutating)" @click="startStory">{{ t('vocabulary.word-story') }}</button>
            <button class="btn btn-secondary btn-sm" type="button" :disabled="!lib.matchPairs.length"
              :title="lib.matchPairs.length ? undefined : t('vocabulary.synonym-group-hint')"
              @click="matchRound = lib.matchPairs">{{ t('vocabulary.synonym-match') }}</button>
            <RouterLink v-if="!lanHides('expressions')" class="btn btn-secondary btn-sm" to="/vocabulary?mode=paraphrase&library=words">{{ t('expressions.practice-words') }}</RouterLink>
            <label class="vwords__check"><input v-model="lib.shuffle" type="checkbox"> {{ t('vocabulary.shuffle-words') }}</label>
          </div>
        </section>
        <section class="vwords__group" aria-labelledby="vwords-group-organize">
          <h3 id="vwords-group-organize" class="field-label">{{ t('vocabulary.group-organize') }}</h3>
          <div class="vwords__tools">
            <button class="btn btn-secondary btn-sm" type="button" :disabled="!lib.importancePatches.size || Boolean(lib.mutating)"
              @click="lib.applyFrequencyImportance">{{ t('vocabulary.grade-by-frequency') }}</button>
            <button class="btn btn-secondary btn-sm" type="button" @click="mistakeBookOpen = true">{{ t('vocabulary.wordbook-mistakes') }}</button>
            <button class="btn btn-secondary btn-sm" type="button" :aria-pressed="lib.mapView" @click="lib.mapView = !lib.mapView">{{ t('vocabulary.word-map') }}</button>
            <button class="btn btn-secondary btn-sm" type="button" :aria-pressed="lib.picking" @click="lib.picking = !lib.picking">{{ t('vocabulary.pick-words') }}</button>
          </div>
        </section>
        <form v-if="lib.picking" class="vwords__tools" @submit.prevent="lib.copyPicked">
          <select v-model="lib.copyTo" class="input" :aria-label="t('vocabulary.add-to-list')" :disabled="Boolean(lib.mutating)">
            <option value="">{{ t('vocabulary.create-a-custom-word-list') }}</option>
            <option v-for="list in lib.namedLists.filter(list => list.id !== lib.studyListId)" :key="list.id" :value="list.id">{{ dictationListTitle(list) }}</option>
          </select>
          <input v-if="!lib.copyTo" v-model.trim="lib.copyTitle" class="input" :placeholder="t('vocabulary.word-list-name')" :aria-label="t('vocabulary.word-list-name')" maxlength="40" required>
          <button class="btn btn-primary btn-sm" :disabled="!lib.picked.size || Boolean(lib.mutating)">{{ t('vocabulary.copy-picked', { count: lib.picked.size }) }}</button>
          <button class="btn btn-ghost btn-sm" type="button" :disabled="!lib.picked.size" @click="lib.picked = new Set()">{{ t('vocabulary.clear-picked') }}</button>
        </form>
      </details>

      <div v-if="lib.selectedBook?.provider === 'idictation' && !lanHides('idictation')" class="vwords__tools online-tools" :aria-label="t('vocabulary.idictation-online-practice')">
        <label>{{ t('vocabulary.practice-mode') }}
          <select v-model.number="onlineMode" class="input">
            <option :value="1">{{ t('vocabulary.dictation') }}</option><option :value="2">{{ t('vocabulary.listen-and-choose-the-meaning') }}</option>
            <option :value="3">{{ t('vocabulary.spell-from-memory') }}</option><option :value="4">{{ t('vocabulary.read-and-choose-the-meaning') }}</option>
          </select>
        </label>
        <label><input v-model="onlineResume" type="checkbox"> {{ t('vocabulary.resume-online-progress') }}</label>
        <button class="btn btn-secondary btn-sm" type="button" :disabled="lib.loading || !lib.unitId" @click="tool = 'training'">{{ t('vocabulary.idictation-practice') }}</button>
        <button class="btn btn-secondary btn-sm" type="button" :disabled="lib.loading || !lib.unitId" @click="tool = 'walkman'">{{ t('vocabulary.audio-player') }}</button>
      </div>

      <p v-if="lib.loading" class="section-meta" role="status">{{ t('vocabulary.loading-word-list') }}</p>
      <div v-else-if="lib.loadError" role="alert">
        <p class="inline-message inline-message-error">{{ lib.loadError }}</p>
        <button class="btn btn-secondary" type="button" @click="lib.load">{{ t('vocabulary.retry') }}</button>
      </div>
      <p v-else-if="!lib.rows.length" role="status">{{ lib.keyword || lib.bin !== '' ? t('vocabulary.no-matching-words') : t('vocabulary.this-list-has-no-saved-words-yet') }}</p>
      <div v-else-if="lib.mapView" class="word-map">
        <section v-for="[group, words] in mappedWords" :key="group">
          <h4>{{ group }} <span class="section-meta">{{ words.length }}</span></h4>
          <ul>
            <li v-for="item in words" :key="item.id">
              <input v-if="lib.picking" type="checkbox" :checked="lib.picked.has(item.id)" :aria-label="t('vocabulary.pick-term', { term: item.term })"
                @change="lib.togglePicked(item.id, $event.target.checked)">
              <strong>{{ item.term }}</strong> <span>{{ item.definition }}</span>
              <WordPronunciation :term="item.term" />
            </li>
          </ul>
        </section>
      </div>
      <div v-else class="vwords__rows">
        <VocabularyWordRow v-for="item in lib.visibleRows" :key="item.id" :item="item" :lib="lib" />
      </div>

      <nav v-if="!lib.mapView && lib.pageCount > 1" class="vwords__pages" :aria-label="t('vocabulary.word-list-pagination')">
        <button class="btn btn-secondary btn-sm" type="button" :disabled="lib.page === 0" @click="lib.page--">{{ t('vocabulary.previous') }}</button>
        <span><input class="input word-page" type="number" min="1" :max="lib.pageCount" :value="lib.page + 1"
          :aria-label="t('vocabulary.jump-to-page')" @change="jumpToPage"> / {{ lib.pageCount }}</span>
        <button class="btn btn-secondary btn-sm" type="button" :disabled="lib.page + 1 >= lib.pageCount" @click="lib.page++">{{ t('vocabulary.next') }}</button>
      </nav>
    </template>

    <dialog ref="editDialog" class="card remove-dialog" aria-labelledby="vocab-edit-title" @close="lib.wordEdit = null">
      <form v-if="lib.wordEdit" class="word-edit-form" @submit.prevent="lib.saveWordEditor">
        <h3 id="vocab-edit-title">{{ t('vocabulary.edit-2') }} {{ lib.wordEdit.term }}</h3>
        <p>{{ t('vocabulary.word-list') }}{{ lib.wordEdit.title }}」</p>
        <label>{{ t('vocabulary.definition') }}<textarea v-model.trim="lib.wordEdit.definition" class="input" rows="3" maxlength="800"></textarea></label>
        <label>{{ t('vocabulary.example') }}<textarea v-model.trim="lib.wordEdit.example" class="input" rows="2" maxlength="1200"></textarea></label>
        <label>{{ t('vocabulary.pronunciation') }}<input v-model.trim="lib.wordEdit.phonetic" class="input" maxlength="120"></label>
        <label>{{ t('vocabulary.word-topic') }}<input v-model.trim="lib.wordEdit.topic" class="input" maxlength="80"></label>
        <label>{{ t('vocabulary.synonym-group') }}<input v-model.trim="lib.wordEdit.synonymGroup" class="input" maxlength="80"
          aria-describedby="vocab-synonym-group-hint"></label>
        <p id="vocab-synonym-group-hint" class="section-meta">{{ t('vocabulary.synonym-group-hint') }}</p>
        <label>{{ t('vocabulary.notes') }}<textarea v-model.trim="lib.wordEdit.note" class="input" rows="3" maxlength="2000"></textarea></label>
        <p v-if="lib.editError" class="inline-message inline-message-error" role="alert">{{ lib.editError }}</p>
        <div class="vwords__tools">
          <button class="btn btn-secondary" type="button" :disabled="Boolean(lib.mutating)" @click="editDialog?.close()">{{ t('vocabulary.cancel') }}</button>
          <button class="btn btn-primary" type="submit" :disabled="Boolean(lib.mutating)">{{ t('vocabulary.save') }}</button>
        </div>
      </form>
    </dialog>

    <dialog ref="removeDialog" class="card remove-dialog" aria-labelledby="vocab-remove-title">
      <h3 id="vocab-remove-title">{{ lib.removing?.clear ? t('vocabulary.clear') + lib.removing.title + '」？' : t('vocabulary.remove') + (lib.removing?.term || '') + '？' }}</h3>
      <p v-if="lib.removing?.listId?.startsWith('list:')">{{ t('vocabulary.removal-keeps-progress-named') }}</p>
      <p v-else-if="lib.removing?.listId">{{ t('vocabulary.removal-keeps-progress-captured') }}</p>
      <p v-else>{{ t('vocabulary.this-removes-the-word-and-its-review') }}</p>
      <div class="vwords__tools">
        <button class="btn btn-secondary" type="button" @click="removeDialog?.close()">{{ t('vocabulary.cancel') }}</button>
        <button class="btn btn-danger" type="button" @click="lib.removeWord">{{ lib.removing?.clear ? t('vocabulary.confirm-clearing') : t('vocabulary.confirm-removal') }}</button>
      </div>
    </dialog>
  </section>
</template>

<script setup>
import { computed, onMounted, reactive, ref } from 'vue'
import { t } from '../../../i18n/index.js'
import { useVocabularyLibrary } from '../useVocabularyLibrary.js'
import { VOCAB_VIEW_SCOPES, VOCAB_WORDS_SCOPE_KEY } from '../vocabStudyLists.js'
import { dictationListTitle } from '../vocabDictationCore.js'
import { posOf } from '../dictation/choiceOptions.js'
import { shuffled } from '../shuffle.js'
import MemoryOverview from '../../memory/MemoryOverview.vue'
import CoreVocabularyCatalog from './CoreVocabularyCatalog.vue'
import VocabularyMoreMenu from './VocabularyMoreMenu.vue'
import VocabularyScopeSelect from './VocabularyScopeSelect.vue'
import VocabularyWordRow from './VocabularyWordRow.vue'
import WordPronunciation from './WordPronunciation.vue'
import WordbookCards from './WordbookCards.vue'
import WordbookStory from './WordbookStory.vue'
import WordbookMistakeList from '../mistakes/WordbookMistakeList.vue'
import SynonymMatch from './SynonymMatch.vue'
import ReadingVocabularySources from './ReadingVocabularySources.vue'
import { lanHides } from '@/utils/lan-mode.js'
import { useDeviceSyncRefresh } from '@/composables/useDeviceSyncRefresh.js'
import { useCompactLayout } from '@/composables/useCompactLayout.js'
import VocabularyTraining from '../../../../../../plug/idictation/VocabularyTraining.vue'
import SynonymStudy from '../../../../../../plug/idictation/SynonymStudy.vue'
import VocabularyWalkman from '../../../../../../plug/idictation/VocabularyWalkman.vue'

const props = defineProps({
  masteryCount: { type: Number, default: 4 },
  initialInventory: Function,
  initialPreferences: Function,
  initialTool: { type: String, default: '' }
})
const emit = defineEmits(['changed', 'study', 'dictate'])
const CARD_LABELS = {
  browse: 'vocabulary.browse-cards', recognition: 'vocabulary.recognition-cards',
  copy: 'vocabulary.copy-spelling', pronunciation: 'vocabulary.pronunciation-practice'
}
const library = useVocabularyLibrary({
  initialInventory: props.initialInventory,
  initialPreferences: props.initialPreferences,
  initialListId: 'all', masteryCount: props.masteryCount, rememberKey: VOCAB_WORDS_SCOPE_KEY, onChanged: () => emit('changed')
})
const lib = reactive(library)
// Small windows keep the search box out and fold sorting and filtering behind one button.
const compact = useCompactLayout()
const filtersOpen = ref(false)
const filterSlot = ref(null)
const activeFilters = computed(() => [lib.sortBy, lib.importance !== 'all', lib.risk, lib.topic].filter(Boolean).length)
const { editDialog, removeDialog } = library
const tool = ref(props.initialTool === 'reading-sources' ? props.initialTool : '')
const onlineMode = ref(1)
const onlineResume = ref(true)
const cardRound = ref(null)
const cardsPanel = ref(null)
const cardsChanged = ref(false)
const storyTerms = ref(null)
const mistakeBookOpen = ref(false)
const matchRound = ref(null)

useDeviceSyncRefresh(() => library.load({ silent: true }), {
  busy: () => library.busy.value || Boolean(tool.value || cardRound.value || storyTerms.value || mistakeBookOpen.value || matchRound.value)
})

const menuItems = computed(() => [
  { key: 'dictate', label: t('vocabulary.dictate-this-list'), disabled: lib.loading || !lib.scopedItems.length || Boolean(lib.loadError || lib.mutating) },
  { key: 'core', label: t('vocabulary.view-core-vocabulary'), disabled: lib.loading },
  ...(lanHides('idictation') ? [] : [{ key: 'synonym', label: t('vocabulary.synonyms') }]),
  { key: 'reading-sources', label: t('vocabulary.reading-vocabulary-sources'), disabled: lib.loading },
  ...(lib.canEditScope && lib.scopedItems.length && !lanHides('vocab-clear-list') ? [{ key: 'clear', label: t('vocabulary.clear-this-list'), disabled: Boolean(lib.mutating) }] : [])
])

const mappedWords = computed(() => {
  const groups = new Map()
  for (const item of lib.rows) {
    const group = item.topic || item.partOfSpeech || posOf(item.definition) || t('vocabulary.uncategorized')
    if (!groups.has(group)) groups.set(group, [])
    groups.get(group).push(item)
  }
  return groups
})

function pickMenu(key) {
  if (key === 'dictate') emit('dictate', dictationTarget())
  else if (key === 'clear') lib.askClearList()
  else tool.value = key
}

// A quick filter has no list of its own, so it hands over its words.
function dictationTarget() {
  const target = { id: lib.dataId, title: lib.scopeTitle }
  return lib.viewScope ? { ...target, words: lib.scopedItems } : { ...target, id: lib.studyListId }
}

function jumpToPage(event) {
  event.target.value = lib.jumpToPage(event.target.valueAsNumber)
}

function selectedPracticeRows() {
  return lib.shuffle ? shuffled(lib.practiceRows) : [...lib.practiceRows]
}

function startCards(mode, words = selectedPracticeRows()) {
  cardRound.value = { id: crypto.randomUUID(), mode, title: lib.scopeTitle,
    words, listId: lib.dataId === 'all' ? null : lib.dataId }
}

async function closeCards() {
  cardRound.value = null
  if (!cardsChanged.value) return
  cardsChanged.value = false
  await lib.notifyChanged()
}

function startScopedDictation() {
  emit('dictate', { ...dictationTarget(), words: selectedPracticeRows() })
}

function practiceMistakes(mode, words) {
  if (mode === 'dictation') emit('dictate', { ...dictationTarget(), words, includeKnown: true })
  else startCards('recognition', words)
}

function startStory() {
  const terms = selectedPracticeRows().map(item => item.term).filter(term => [...term].length <= 120)
  if (terms.length < 2) {
    lib.actionError = t('vocabulary.story-too-few-words')
    return
  }
  storyTerms.value = terms.slice(0, 20)
}

function closeCore() {
  tool.value = ''
  emit('changed')
  void lib.load()
}

// Closes the innermost open practice view; false when the list itself is showing.
function closeTool() {
  if (cardRound.value) {
    if (!cardsPanel.value?.saving) void closeCards()
  } else if (storyTerms.value) storyTerms.value = null
  else if (mistakeBookOpen.value) mistakeBookOpen.value = false
  else if (matchRound.value) matchRound.value = null
  else if (tool.value) closeCoreOrTool()
  else return false
  return true
}

function closeCoreOrTool() {
  if (tool.value === 'core') closeCore()
  else tool.value = ''
}

function handleEscape(event) {
  if (event.defaultPrevented || event.target.closest('dialog[open]') || lib.mutating) return
  if (closeTool()) event.preventDefault()
}

onMounted(() => { void lib.start() })
</script>

<style scoped>
.vwords { display: grid; gap: var(--anth-space-4); min-width: 0; }
.vwords__head, .vwords__scope, .vwords__actions, .vwords__filters, .vwords__tools, .vwords__pages {
  display: flex; align-items: center; flex-wrap: wrap; gap: var(--anth-space-2);
}
.vwords__head { justify-content: space-between; }
.vwords__rows { display: grid; gap: var(--anth-space-2); }
.vwords__search { flex: 1 1 12rem; }
.vwords__filters .input, .vwords__tools .input { width: auto; max-width: 100%; }
.vwords__filters .vwords__search { width: auto; }
.vwords__overview, .vwords__panel, .vwords__slot { display: contents; }
.vwords__pages { justify-content: space-between; }
.vwords__check { display: inline-flex; align-items: center; gap: .35rem; white-space: nowrap; }
.wordbook-controls { display: grid; gap: var(--anth-space-2); }
.wordbook-controls .vwords__tools { margin-block: var(--anth-space-2); }
.vwords__group { min-width: 0; }
.vwords__group h3 { margin: var(--anth-space-3) 0 0; }
.wordbook-controls summary { cursor: pointer; color: var(--anth-ink-muted); }
.online-tools { padding-block: var(--anth-space-2); border-block-start: 1px solid var(--anth-rule); }
.word-importance { width: 4rem; }
.word-page { width: 5rem; }
.word-map { display: grid; grid-template-columns: repeat(auto-fit, minmax(min(100%, 20rem), 1fr)); gap: var(--anth-space-3); }
.word-map > section { border: 1px solid var(--anth-rule); border-radius: var(--anth-radius-card); padding: var(--anth-space-3); min-width: 0; }
.word-map h4 { margin-top: 0; }
.word-map ul { display: grid; gap: var(--anth-space-2); list-style: none; padding: 0; }
.word-map li { overflow-wrap: anywhere; }
.remove-dialog { max-width: min(28rem, calc(100vw - 2rem)); }
.remove-dialog::backdrop { background: #1f1d1a70; }
.word-edit-form { display: grid; gap: var(--anth-space-2); }
.word-edit-form h3, .word-edit-form p { margin: 0; }
.word-edit-form label { display: grid; gap: .25rem; }

@media (max-width: 1100px), (max-height: 800px) {
  .vwords { display: flex; flex-wrap: wrap; align-items: center; gap: 6px var(--anth-space-2); }
  .vwords > * { flex: 0 0 100%; min-width: 0; }
  /* Clear of the page's settings button, which sits on this row. */
  .vwords__head { padding-inline-end: 6rem; }
  .vwords > .vwords__filters { flex: 1 1 11rem; }
  .vwords > .wordbook-controls:not([open]) { flex: 0 0 auto; }
  .vwords__overview { display: block; min-width: 0; }
  .vwords__search { flex: 1 1 6rem; min-width: 0; }
  .vwords__panel { display: flex; flex-basis: 100%; flex-wrap: wrap; align-items: center; gap: var(--anth-space-2); }
  .vwords__slot { display: block; flex-basis: 100%; }
  .vwords__slot h3 { margin-top: 0; }
}

/* Phone: quick scopes on the first row, then the list picker beside the two actions. */
@media (max-width: 640px) {
  .vwords__head { row-gap: 4px; padding-inline-end: 0; }
  .vwords__scope { display: contents; }
  .vwords__head::after { content: ''; order: 1; flex-basis: 100%; }
  .vwords__scope > :not(.segmented), .vwords__actions { order: 2; }
  .vwords__scope > :not(.segmented) { flex: 1 1 0; min-width: 0; width: 100%; }
}
</style>
