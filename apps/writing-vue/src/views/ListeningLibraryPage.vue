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
        <LibraryFilters v-model:source="sourceFilter" v-model:part="partFilter" :parts="listeningParts"
          :extra-sources="extraSources" />
        <div v-if="!loading && !error && allAssets.length && !sourceFilter.startsWith('idictation')" class="listening-library__toolbar" role="group" :aria-label="t('listening.listening-filters')">
          <label class="listening-library__filter">
            <span>{{ t('listening.scenario') }}</span>
            <select v-model="categoryFilter" class="input">
              <option value="all">{{ t('listening.all-scenarios') }}</option>
              <option v-for="category in categories" :key="category" :value="category">{{ category }}</option>
            </select>
          </label>
          <label class="listening-library__filter">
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
            <button type="button" class="segmented-item" :aria-pressed="favoritesOnly" :disabled="!flagsReady"
              data-listening-favorites-filter @click="favoritesOnly = !favoritesOnly">{{ t('listening.favourites-only') }}</button>
          </div>
          <p class="listening-library__count" role="status">{{ filteredAssets.length }} {{ t('listening.sets') }}</p>
        </div>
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
      <JiufenDrafts channel="listening" />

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

      <div v-else class="listening-library__list">
        <article
          v-for="item in visibleAssets"
          :key="item.id"
          class="listening-card"
          data-listening-asset-id
        >
          <div class="listening-card__main">
            <h2 class="heading-serif listening-card__title">{{ item.title || t('listening.untitled-listening-set') }}</h2>
            <p class="listening-card__meta">
              <LibraryAccuracyDot
                v-if="supportsFlags(item)"
                data-listening-manually-done
                :accuracy="flags.get(item.id)?.averageAccuracy ?? null"
                :attempts="flags.get(item.id)?.attemptCount ?? 0"
                :pressed="Boolean(flags.get(item.id)?.isManuallyDone)"
                :disabled="!flagsReady || pendingFlags.has(item.id)"
                :item-title="item.title || t('listening.untitled-listening-set')"
                @toggle="toggleFlag(item.id, 'isManuallyDone')"
              />
              <span v-if="item.provider">{{ item.provider.startsWith('idictation') ? t('listening.idictation') : t('listening.jiufen') }}</span>
              <span v-if="item.category">{{ item.category }}</span>
              <span v-if="item.difficulty">{{ difficultyLabel(item.difficulty) }}</span>
              <span v-if="item.frequency">{{ frequencyLabel(item.frequency) }}</span>
            </p>
            <div v-if="item.sourceTags?.length || item.hotlist?.length" class="listening-card__kinds" :aria-label="t('listening.source-labels')">
              <span v-if="item.hotlist?.length" class="tag tag-accent" :title="t('listening.jiufen-trending-over-7-days')" data-hotlist-tag>{{ t('listening.trending') }}</span>
              <span v-for="tag in item.sourceTags" :key="tag" class="tag tag-neutral listening-card__source" data-source-tag>{{ tag }}</span>
            </div>
            <div v-if="listeningKindTags(item).length" class="listening-card__kinds">
              <span v-for="kind in listeningKindTags(item)" :key="kind.key" class="listening-kind">
                {{ kind.label }}
              </span>
            </div>
          </div>
          <LibraryFavoriteStar
            v-if="supportsFlags(item)"
            class="listening-card__star"
            data-listening-favorite
            :pressed="Boolean(flags.get(item.id)?.isFavorite)"
            :disabled="!flagsReady || pendingFlags.has(item.id)"
            :label="item.title || ''"
            @toggle="toggleFlag(item.id, 'isFavorite')"
          />
          <div class="listening-card__actions">
            <span v-if="item.available === false">{{ t('listening.access-unavailable') }}</span>
            <button v-else-if="item.provider" class="btn btn-primary listening-card__start" type="button" :disabled="openingRemote" @click="openRemote(item)">
              {{ item.practiceKind === 'material' ? t('listening.open-intensive-listening') : item.provider.startsWith('idictation') ? t('listening.open-test') : t('listening.start-practice') }}
            </button>
            <router-link v-else v-slot="{ href }" custom :to="localTarget(item)">
              <a class="btn btn-primary listening-card__start" :href="href" @click="openLocal(item, $event)">{{ t('listening.start-practice') }}</a>
            </router-link>
          </div>
        </article>
      </div>
      <div v-if="hasMoreAssets" ref="sentinel" class="listening-library__sentinel" aria-hidden="true"></div>
    </template>
    </div>
  </section>
</template>

<script setup>
import { t } from '../i18n/index.js'
import { useRoute, useRouter } from 'vue-router'
import { computed, onMounted, ref, watch } from 'vue'
import { lanBlocksSource, lanSources } from '@/utils/lan-mode.js'
import LibraryAccuracyDot from '@/components/library/LibraryAccuracyDot.vue'
import LibraryFavoriteStar from '@/components/library/LibraryFavoriteStar.vue'
import LibrarySearchCard from '@/components/library/LibrarySearchCard.vue'
import { useIncrementalList } from '@/composables/useInfiniteScroll.js'
import { listListeningAssets as listeningListAssets } from '@/api/listening-repository.js'
import { getPracticeLibraryProgress, updatePracticeLibraryFlags } from '@/api/practice-library-progress.js'
import { beginPracticeLibraryQueue } from '@/modules/practice-library/practiceLibraryQueue.js'
import ProviderPrompt from '@/components/library/ProviderPrompt.vue'
import LibraryFilters from '../../../../plug/jiufen/LibraryFilters.vue'
import JiufenDrafts from '@/components/JiufenDrafts.vue'
import ArticleFilters from '../../../../plug/idictation/ArticleFilters.vue'
import {articleBusy,articleBooks,articleCards,openArticle} from '../../../../plug/idictation/articleLibrary.js'
import { listeningExamCards, listeningBusy, listeningError, loadListeningCatalog, openListening } from '../../../../plug/idictation/listeningLibrary.js'
import {connected as jiufenConnected, syncing as jiufenSyncing, remoteCards, openNativeUnit} from '../../../../plug/jiufen/library.js'
import MascotState from '@/components/mascot/MascotState.vue'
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
const listeningParts = ['P1','P2','P3','P4']
const sourceFilter = ref('all'), partFilter = ref('all')
const extraSources = lanSources([
  { value: 'idictation', get label() { return t('listening.idictation-intensive-listening') } },
  { value: 'idictation-exam', get label() { return t('listening.idictation-past-papers') } },
  { value: 'idictation-jijing', get label() { return t('listening.idictation-recalled-questions') } }
])
// A source the tablet cannot use falls back to the default one.
watch(sourceFilter, (value) => { if (lanBlocksSource(value)) sourceFilter.value = 'all' })
const allAssets = computed(() => [...assets.value, ...onlineListening.value, ...articleCards.value, ...listeningExamCards.value].sort((a,b)=>a.title.localeCompare(b.title)))
const providerPrompt = computed(() => {
  const source = sourceFilter.value
  if (source === 'jiufen') return jiufenSyncing.value ? 'loading' : jiufenConnected.value ? '' : 'jiufen'
  if (!source.startsWith('idictation')) return ''
  if (source === 'idictation') return articleBusy.value ? 'loading' : articleBooks.value.length ? '' : 'idictation'
  if (listeningBusy.value) return 'loading'
  return listeningExamCards.value.some(item => item.provider === source) ? '' : 'idictation'
})
const categories = computed(() => uniqueValues(allAssets.value.map((asset) => asset.category)))
const frequencies = computed(() => uniqueValues(
  allAssets.value.map((asset) => String(asset.frequency || '').trim().toLowerCase())
))
const filteredAssets = computed(() => allAssets.value.filter((asset) => {
  if (titleQuery.value && !String(asset.title || '').toLowerCase().includes(titleQuery.value)) return false
  if (sourceFilter.value !== 'all' && sourceFilter.value !== (asset.provider || 'local')) return false
  if (favoritesOnly.value && !sourceFilter.value.startsWith('idictation') && !flags.value.get(asset.id)?.isFavorite) return false
  if (sourceFilter.value === 'idictation-jijing' && Boolean(asset.paperId) !== (jijingScope.value === 'part')) return false
  if (sourceFilter.value === 'all' && asset.provider === 'idictation-jijing' && asset.paperId) return false
  if(asset.practiceKind==='material')return true
  const parts = asset.parts?.length ? asset.parts : [asset.category]
  if (partFilter.value !== 'all' && !parts.includes(partFilter.value)) return false
  if (sourceFilter.value === 'idictation-exam' || sourceFilter.value === 'idictation-jijing') return true
  const category = String(asset.category || '').trim()
  const frequency = String(asset.frequency || '').trim().toLowerCase()
  if (categoryFilter.value !== 'all' && category !== categoryFilter.value) return false
  if (frequencyFilter.value !== 'all' && frequency !== frequencyFilter.value) return false
  if (hotlistOnly.value && !asset.hotlist?.some(entry => partFilter.value === 'all' || entry.part === partFilter.value)) return false
  return true
}))
const { visibleItems: visibleAssets, hasMore: hasMoreAssets, sentinel } = useIncrementalList(filteredAssets, {
  resetOn: () => [titleQuery.value, sourceFilter.value, partFilter.value, categoryFilter.value, frequencyFilter.value, hotlistOnly.value, favoritesOnly.value, jijingScope.value].join('|')
})
const practiceQueueEntries = computed(() => filteredAssets.value.filter(item => supportsFlags(item) && item.available !== false)
  .map(item => ({ id: item.id, assetId: item.provider ? undefined : item.id, activity: 'listening', provider: item.provider, unitId: item.unitId })))

function supportsFlags(item) {
  return item.practiceKind !== 'material' && (!item.provider || item.provider === 'jiufen')
}

async function loadFlags() {
  flagLoadError.value = ''
  try {
    const entries = await getPracticeLibraryProgress('listening')
    flags.value = new Map(entries.map(entry => [entry.assetId, entry]))
    flagsReady.value = true
  } catch (failure) {
    flagLoadError.value = failure?.message || t('listening.listening-favourites-and-completion-marks-are')
  }
}

async function toggleFlag(assetId, key) {
  if (!flagsReady.value || pendingFlags.value.has(assetId)) return
  pendingFlags.value.add(assetId)
  flagWriteError.value = ''
  const current = flags.value.get(assetId)
  try {
    const saved = await updatePracticeLibraryFlags('listening', assetId, { [key]: !current?.[key] })
    flags.value.set(assetId, { ...current, ...saved })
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

const router = useRouter()
const route = useRoute()
const openingRemote = ref(false)
const openError = ref('')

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
.listening-card { position: relative; }
.listening-card__star { position: absolute; top: var(--anth-space-2); right: var(--anth-space-2); }
.listening-card__actions {
  display: flex;
  align-items: center;
  justify-content: flex-end;
  flex-wrap: wrap;
  gap: var(--anth-space-2);
}
.listening-card__actions button[aria-pressed='true'] {
  border-color: var(--anth-accent-ink);
  background: var(--anth-accent-soft);
  color: var(--anth-accent-ink);
}
@media (max-width: 700px) {
  .listening-card__actions { justify-content: flex-start; }
}
</style>
