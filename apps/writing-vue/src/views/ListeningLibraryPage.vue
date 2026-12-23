<template>
  <section class="listening-library workspace" data-listening-library>
    <LibrarySearchCard data-tour="library-listening-header" :search-label="t('listening.search-listening-sets')">
      <template #heading>
        <p class="page-header-kicker">{{ t('listening.listening') }}</p>
        <h1>{{ t('listening.listening-library') }}</h1>
      </template>
      <template #search>
        <input
          id="listening-search"
          v-model="searchKeyword"
          type="search"
          class="input"
          :placeholder="t('listening.search-listening-sets')"
          :aria-label="t('listening.search-listening-sets')"
        >
      </template>

      <div class="listening-library__controls">
        <button v-if="!suiteDraft" class="btn btn-secondary btn-sm" type="button" data-listening-suite-open @click="openSuiteSelector">{{ t('listening.suite-practice') }}</button>
        <LibraryFilters v-model:source="sourceFilter" v-model:part="partFilter" :parts="SUITE_PARTS" :show-source="!suiteDraft"
          :extra-sources="extraSources" />
        <div v-if="!loading && !error && allAssets.length && !sourceFilter.startsWith('idictation')" class="listening-library__toolbar" role="group" :aria-label="t('listening.listening-filters')">
          <label v-if="categories.length" class="listening-library__filter">
            <span>{{ t('listening.scenario') }}</span>
            <select v-model="categoryFilter" class="input">
              <option value="all">{{ t('listening.all-scenarios') }}</option>
              <option v-for="category in categories" :key="category" :value="category">{{ category }}</option>
            </select>
          </label>
          <label v-if="frequencies.length" class="listening-library__filter">
            <span>{{ t('listening.frequency') }}</span>
            <select v-model="frequencyFilter" class="input">
              <option value="all">{{ t('listening.all-frequencies') }}</option>
              <option v-for="frequency in frequencies" :key="frequency" :value="frequency">
                {{ frequencyLabel(frequency) }}
              </option>
            </select>
          </label>
          <div class="segmented listening-library__toggles" role="group" :aria-label="t('listening.library-filters')">
            <button type="button" class="segmented-item" :class="{ active: hotlistOnly }"
              :aria-pressed="hotlistOnly" data-hotlist-filter @click="hotlistOnly = !hotlistOnly">{{ t('listening.trending') }}</button>
            <button type="button" class="segmented-item" :class="{ active: favoritesOnly }" :aria-pressed="favoritesOnly" :disabled="!flagsReady"
              data-listening-favorites-filter @click="favoritesOnly = !favoritesOnly">{{ t('listening.favourites-only') }}</button>
          </div>
          <p class="listening-library__count" role="status">{{ filteredAssets.length }} {{ t('listening.sets') }}</p>
        </div>
        <p v-if="hotlistView && hotlistSkipped" class="listening-library__note" role="status">{{ t('listening.trending-recall-skipped') }}</p>
      </div>

      <ArticleFilters v-if="sourceFilter==='idictation'" />
      <div v-if="sourceFilter==='idictation-exam'" class="listening-library__provider-controls">
        <button class="btn btn-secondary" type="button" :disabled="listeningBusy" @click="loadListeningCatalog()">
          {{ listeningBusy ? t('listening.loading-cambridge-ielts-listening') : t('listening.load-cambridge-ielts-academic-listening') }}
        </button>
        <p v-if="listeningError" class="inline-message inline-message-error" role="alert">{{ listeningError }}</p>
      </div>
      <div v-if="sourceFilter==='idictation-jijing'" class="listening-library__provider-controls">
        <button class="btn btn-secondary" type="button" :disabled="listeningBusy" @click="loadListeningCatalog('jijing')">
          {{ listeningBusy ? t('listening.loading-recalled-listening-questions') : t('listening.load-recalled-listening-questions') }}
        </button>
        <label>{{ t('listening.practice-scope') }}
          <select v-model="jijingScope" class="input">
            <option value="suite">{{ t('listening.full-set') }}</option>
            <option value="part">{{ t('listening.single-part') }}</option>
          </select>
        </label>
        <p v-if="listeningError" class="inline-message inline-message-error" role="alert">{{ listeningError }}</p>
      </div>
    </LibrarySearchCard>

    <div class="listening-library__body scroll-region">
      <JiufenDrafts channel="listening" @recovered="loadFlags" />

      <p v-if="openError" class="inline-message inline-message-error" role="alert">{{ openError }}</p>
      <p v-if="flagLoadError" class="inline-message inline-message-error" role="alert">
        {{ flagLoadError }} <button class="btn btn-secondary btn-sm" type="button" @click="loadFlags">{{ t('history.retry') }}</button>
      </p>
      <p v-if="flagWriteError" class="inline-message inline-message-error" role="alert">{{ flagWriteError }}</p>
      <p v-if="loading" class="listening-library__status" role="status" aria-live="polite">{{ t('listening.loading-the-listening-library') }}</p>

      <MascotState
        v-else-if="error"
        kind="error"
        class="listening-library__state"
        role="alert"
        :title="error"
      >
        <button class="btn btn-secondary" type="button" @click="loadAssets">{{ t('history.retry') }}</button>
      </MascotState>

      <ProviderPrompt v-else-if="!filteredAssets.length && providerPrompt" :state="providerPrompt" />
      <MascotState
        v-else-if="!allAssets.length"
        kind="empty"
        class="listening-library__state"
        :title="sourceFilter==='idictation'?t('listening.select-an-intensive-listening-book'):t('listening.the-listening-library-is-empty')"
        :desc="sourceFilter==='idictation'?t('listening.load-and-select-a-book-above'):t('listening.connect-a-provider-account-to-load')"
      />

      <template v-else>
        <p v-if="!filteredAssets.length" class="listening-library__status" role="status">
          {{ t('listening.no-listening-sets-match-these-filters') }}
        </p>

        <div v-else class="library-card-grid">
          <LibraryAssetCard
            v-for="item in visibleAssets"
            :key="item.id"
            class="listening-card"
            activity="listening"
            :asset="item"
            :parts="partsOf(item)"
            :selected-part="partFilter"
            :source="item.provider ? t(item.provider.startsWith('idictation') ? 'listening.idictation' : 'listening.jiufen') : ''"
            :show-rank="hotlistView"
            :selecting="Boolean(suiteDraft)"
            :highlight="searchKeyword.trim()"
            :kinds="listeningKindTags(item)"
            :progress="supportsFlags(item) ? flags.get(item.id) || {} : null"
            :flags-disabled="!flagsReady || pendingFlags.has(item.id)"
            @set-flag="setLibraryFlag"
          >
            <template #tags>
              <span v-if="categoryLabel(item)" class="tag tag-neutral">{{ categoryLabel(item) }}</span>
              <span v-if="item.difficulty" class="tag tag-neutral">{{ difficultyLabel(item.difficulty) }}</span>
              <span v-if="item.frequency" class="tag" :class="item.frequency === 'high' ? 'tag-accent' : 'tag-neutral'">{{ frequencyLabel(item.frequency) }}</span>
            </template>
            <span v-if="item.available === false">{{ t('listening.access-unavailable') }}</span>
            <button v-else-if="suiteDraft" class="btn btn-sm" type="button" data-listening-suite-pick
              :class="suiteDraft[item.parts[0]]?.id === item.id ? 'btn-secondary' : 'btn-primary'"
              :aria-pressed="suiteDraft[item.parts[0]]?.id === item.id" :disabled="suiteBusy" @click="pickSuiteCard(item)">
              {{ pickLabel(item) }}
            </button>
            <button v-else-if="item.provider" class="btn btn-secondary btn-sm listening-card__start" type="button" :disabled="openingRemote" @click="openRemote(item)">
              {{ item.practiceKind === 'material' ? t('listening.open-intensive-listening') : item.provider.startsWith('idictation') ? t('listening.open-test') : t('listening.start-practice') }}
            </button>
            <router-link v-else v-slot="{ href }" custom :to="localTarget(item)">
              <a class="btn btn-secondary btn-sm listening-card__start" :href="href" @click="openLocal(item, $event)">{{ t('listening.start-practice') }}</a>
            </router-link>
          </LibraryAssetCard>
        </div>
        <div v-if="hasMoreAssets" ref="sentinel" class="listening-library__sentinel" aria-hidden="true"></div>
      </template>

      <LibrarySuiteSelection
        v-if="suiteDraft"
        data-listening-suite-draft
        :parts="SUITE_PARTS"
        :picks="suiteDraft"
        :title="t('listening.suite-set')"
        :hint="t('listening.suite-pick-one-per-part')"
        :confirm-label="t('listening.suite-start')"
        :ready="suiteReady"
        :busy="suiteBusy"
        :error="suiteError"
        @focus-part="partFilter = $event"
        @remove="removeSuitePick"
        @cancel="cancelSuiteDraft"
        @confirm="confirmSuite"
      />
    </div>

    <ReadingSuiteSelector
      :suite-mode-selector-open="suiteOpen"
      :suite-flow-options="suiteFlowOptions"
      :selected-suite-flow-mode="suiteFlowMode"
      :suite-frequency-options="suiteScopeOptions"
      v-model:selected-suite-frequency-scope="suiteScope"
      :busy="suiteBusy"
      :error="suiteError || suiteBlocker"
      @close-suite-mode-selector="closeSuiteSelector"
      @select-suite-flow-mode="selectSuiteFlow"
    />
  </section>
</template>

<script setup>
import { t } from '../i18n/index.js'
import { useRoute, useRouter } from 'vue-router'
import { computed, onMounted, ref, watch } from 'vue'
import { lanBlocksSource, lanSources } from '@/utils/lan-mode.js'
import LibraryAssetCard from '@/components/library/LibraryAssetCard.vue'
import LibrarySuiteSelection from '@/components/library/LibrarySuiteSelection.vue'
import LibrarySearchCard from '@/components/library/LibrarySearchCard.vue'
import { useIncrementalList } from '@/composables/useInfiniteScroll.js'
import { listListeningAssets as listeningListAssets } from '@/api/listening-repository.js'
import { getPracticeLibraryProgress, updatePracticeLibraryFlags } from '@/api/commands.js'
import { beginPracticeLibraryQueue } from '@/modules/practice-library/practiceLibraryQueue.js'
import ProviderPrompt from '@/components/library/ProviderPrompt.vue'
import LibraryFilters from '../../../../plug/jiufen/LibraryFilters.vue'
import JiufenDrafts from '@/components/JiufenDrafts.vue'
import ArticleFilters from '../../../../plug/idictation/ArticleFilters.vue'
import {articleBusy,articleBooks,articleCards,openArticle} from '../../../../plug/idictation/articleLibrary.js'
import { listeningExamCards, listeningBusy, listeningError, loadListeningCatalog, openListening } from '../../../../plug/idictation/listeningLibrary.js'
import {connected as jiufenConnected, syncing as jiufenSyncing, remoteCards, openNativeUnit} from '../../../../plug/jiufen/library.js'
import { hasHotlistGaps, hotlistComparator } from '../../../../plug/jiufen/hotlist.js'
import MascotState from '@/components/mascot/MascotState.vue'
import ReadingSuiteSelector from '@/modules/practice-reading/components/ReadingSuiteSelector.vue'
import { useTauriPreferences } from '@/composables/useTauriPreferences.js'
import { SUITE_PARTS, isSuiteCandidate } from '@/modules/practice-listening/listeningSuite.js'
import { useListeningSuiteStart } from '@/modules/practice-listening/useListeningSuiteStart.js'
import {
  difficultyLabel,
  frequencyLabel,
  listeningKindTags
} from '@/modules/practice-listening/listeningTags.js'

const loading = ref(true)
const error = ref('')
const assets = ref([])
const searchKeyword = ref('')
const titleQuery = computed(() => searchKeyword.value.trim().toLowerCase())
const categoryFilter = ref('all')
const frequencyFilter = ref('all')
const hotlistOnly = ref(false)
const favoritesOnly = ref(false)
const flags = ref(new Map())
const pendingFlags = ref(new Set())
const flagsReady = ref(false)
const flagLoadError = ref('')
const flagWriteError = ref('')
const jijingScope = ref('suite')

const onlineListening = remoteCards('listening')
const router = useRouter()
const route = useRoute()
const {
  open: suiteOpen, flowMode: suiteFlowMode, scope: suiteScope, busy: suiteBusy, error: suiteError,
  blocker: suiteBlocker, draft: suiteDraft, ready: suiteReady,
  flowOptions: suiteFlowOptions, scopeOptions: suiteScopeOptions,
  openSelector: openSuiteSelector, close: closeSuiteSelector, selectFlow, pick: pickSuiteCard,
  remove: removeSuitePick, cancel: cancelSuiteDraft, confirm: confirmSuite
} = useListeningSuiteStart({
  cards: onlineListening, connected: jiufenConnected, syncing: jiufenSyncing,
  preferences: useTauriPreferences(['listening_suite_flow_mode']), router
})
const sourceFilter = ref('all'), partFilter = ref('all')
const extraSources = lanSources([
  { value: 'idictation', get label() { return t('listening.idictation-intensive-listening') } },
  { value: 'idictation-exam', get label() { return t('listening.idictation-past-papers') } },
  { value: 'idictation-jijing', get label() { return t('listening.idictation-recalled-questions') } }
])
// A source the tablet cannot use falls back to the default one.
watch(sourceFilter, (value) => { if (lanBlocksSource(value)) sourceFilter.value = 'all' })
const allAssets = computed(() => [...assets.value, ...onlineListening.value, ...articleCards.value, ...listeningExamCards.value].sort((a, b) => String(a.title || '').localeCompare(b.title || '')))
const providerPrompt = computed(() => {
  const source = sourceFilter.value
  if (source === 'jiufen') return jiufenSyncing.value ? 'loading' : jiufenConnected.value ? '' : 'jiufen'
  if (!source.startsWith('idictation')) return ''
  if (source === 'idictation') return articleBusy.value ? 'loading' : articleBooks.value.length ? '' : 'idictation'
  if (listeningBusy.value) return 'loading'
  return listeningExamCards.value.some(item => item.provider === source) ? '' : 'idictation'
})
// iDictation sources hide the toolbar, so the trending toggle does not apply to them.
const hotlistView = computed(() => hotlistOnly.value && !sourceFilter.value.startsWith('idictation'))
const sourceAssets = computed(() => allAssets.value.filter(asset => suiteDraft.value
  ? isSuiteCandidate(asset)
  : sourceFilter.value === 'all' || sourceFilter.value === (asset.provider || 'local')))
const hotlistSkipped = computed(() => hasHotlistGaps(onlineListening.value, sourceAssets.value, partFilter.value))
function partsOf(asset) {
  if (asset.parts?.length) return asset.parts
  return SUITE_PARTS.includes(asset.category) ? [asset.category] : []
}

// Jiufen stores the Part list as its category. Only local categories describe scenarios.
function categoryLabel(asset) {
  const category = String(asset.category || '').trim()
  return category === partsOf(asset).join(' / ') ? '' : category
}

const categories = computed(() => uniqueValues(
  sourceAssets.value.filter(asset => !asset.provider).map(categoryLabel)
))
const frequencies = computed(() => uniqueValues(
  sourceAssets.value.map(asset => String(asset.frequency || '').trim().toLowerCase())
))
watch(categories, values => { if (!values.includes(categoryFilter.value)) categoryFilter.value = 'all' })
watch(frequencies, values => { if (!values.includes(frequencyFilter.value)) frequencyFilter.value = 'all' })

const matchingAssets = computed(() => sourceAssets.value.filter((asset) => {
  if (titleQuery.value && !String(asset.title || '').toLowerCase().includes(titleQuery.value)) return false
  if (favoritesOnly.value && !sourceFilter.value.startsWith('idictation') && !flags.value.get(asset.id)?.isFavorite) return false
  if (sourceFilter.value === 'idictation-jijing' && Boolean(asset.paperId) !== (jijingScope.value === 'part')) return false
  if (sourceFilter.value === 'all' && asset.provider === 'idictation-jijing' && asset.paperId) return false
  if(asset.practiceKind==='material')return !hotlistView.value
  if (partFilter.value !== 'all' && !partsOf(asset).includes(partFilter.value)) return false
  if (sourceFilter.value === 'idictation-exam' || sourceFilter.value === 'idictation-jijing') return true
  const category = String(asset.category || '').trim()
  const frequency = String(asset.frequency || '').trim().toLowerCase()
  if (categoryFilter.value !== 'all' && category !== categoryFilter.value) return false
  if (frequencyFilter.value !== 'all' && frequency !== frequencyFilter.value) return false
  if (hotlistOnly.value && !asset.hotlist?.some(entry => partFilter.value === 'all' || entry.part === partFilter.value)) return false
  return true
}))
const filteredAssets = computed(() => hotlistView.value
  ? [...matchingAssets.value].sort(hotlistComparator(matchingAssets.value, partFilter.value))
  : matchingAssets.value)
const { visibleItems: visibleAssets, hasMore: hasMoreAssets, sentinel } = useIncrementalList(filteredAssets, {
  resetOn: () => [titleQuery.value, sourceFilter.value, partFilter.value, categoryFilter.value, frequencyFilter.value, hotlistOnly.value, favoritesOnly.value, jijingScope.value].join('|')
})
const practiceQueueEntries = computed(() => filteredAssets.value.filter(item => supportsFlags(item) && item.available !== false)
  .map(item => ({ id: item.id, assetId: item.provider ? undefined : item.id, activity: 'listening', provider: item.provider, unitId: item.unitId })))

function supportsFlags(item) {
  return item.practiceKind !== 'material' && (!item.provider || item.provider === 'jiufen')
}

let flagRead = 0
async function loadFlags() {
  const request = ++flagRead
  flagLoadError.value = ''
  try {
    const entries = await getPracticeLibraryProgress('listening')
    if (request !== flagRead) return
    flags.value = new Map(entries.map(entry => [entry.assetId, entry]))
    flagsReady.value = true
  } catch (failure) {
    if (request !== flagRead) return
    flagLoadError.value = failure?.message || t('listening.listening-favourites-and-completion-marks-are')
  }
}

async function setLibraryFlag(assetId, patch) {
  if (!flagsReady.value || pendingFlags.value.has(assetId)) return
  pendingFlags.value.add(assetId)
  flagWriteError.value = ''
  try {
    const saved = await updatePracticeLibraryFlags('listening', assetId, patch)
    flags.value.set(assetId, { ...flags.value.get(assetId), ...saved })
  } catch (failure) {
    flagWriteError.value = failure?.message || t('listening.could-not-save-the-mark-try')
  } finally {
    pendingFlags.value.delete(assetId)
  }
}

function uniqueValues(values) {
  return [...new Set(values.map((value) => String(value || '').trim()).filter(Boolean))]
    .sort((left, right) => left.localeCompare(right, 'zh-Hans-CN'))
}

async function loadAssets() {
  loading.value = true
  error.value = ''
  try {
    const { items } = await listeningListAssets()
    assets.value = Array.isArray(items) ? items : []
  } catch (loadError) {
    console.warn('加载听力题库失败:', loadError)
    assets.value = []
    error.value = loadError?.message
      ? t('listening.could-not-load-the-listening-library-2', { p0: (loadError.message) })
      : t('listening.could-not-load-the-listening-library-3')
  } finally {
    loading.value = false
  }
}

const openingRemote = ref(false)
const openError = ref('')

function selectSuiteFlow(mode) {
  void selectFlow(mode)
  if (!suiteDraft.value) return
  // Picking starts from the whole library, whatever was being browsed.
  sourceFilter.value = 'all'
  partFilter.value = 'all'
  searchKeyword.value = ''
  categoryFilter.value = 'all'
  frequencyFilter.value = 'all'
  hotlistOnly.value = false
  favoritesOnly.value = false
}

function pickLabel(item) {
  const part = item.parts[0]
  const pick = suiteDraft.value[part]
  if (pick?.id === item.id) return t('reading.selected')
  return t(pick ? 'reading.replace' : 'listening.suite-pick', { p0: part })
}

function localTarget(item) {
  return { name: 'PracticeListening', params: { assetId: item.id } }
}

function withPracticeQueue(target, item, entries) {
  if (!supportsFlags(item) || typeof target?.params?.assetId !== 'string') return target
  const queue = beginPracticeLibraryQueue('listening', entries, item.id, target.params.assetId)
  return { ...target, query: { ...target.query, ...queue } }
}

function openLocal(item, event) {
  if (event.defaultPrevented || event.button !== 0 || event.metaKey || event.ctrlKey || event.shiftKey || event.altKey) return
  event.preventDefault()
  void router.push(withPracticeQueue(localTarget(item), item, practiceQueueEntries.value))
}

async function openRemote(item) {
  if (openingRemote.value) return
  openingRemote.value = true
  openError.value = ''
  const origin = route.fullPath
  const entries = practiceQueueEntries.value
  try {
    const open = { idictation: openArticle, 'idictation-exam': openListening, 'idictation-jijing': openListening }[item.provider] || openNativeUnit
    const target = await open(item)
    if (route.fullPath === origin) await router.push(withPracticeQueue(target, item, entries))
  } catch (failure) {
    openError.value = failure?.message || String(failure)
  } finally {
    openingRemote.value = false
  }
}
onMounted(() => {
  void loadAssets()
  void loadFlags()
})
</script>

<style src="../modules/practice-listening/styles/listening.css"></style>

<style scoped>
.listening-library__note { margin: 0; font-size: var(--anth-text-small-size); color: var(--anth-ink-muted); }
</style>
