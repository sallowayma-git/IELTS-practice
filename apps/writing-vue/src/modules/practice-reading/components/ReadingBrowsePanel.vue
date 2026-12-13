<template>
  <div id="browse-view" :class="['view', 'hero-section', { active: activeView === 'browse' }]" data-reading-browse>
    <LibrarySearchCard class="browse-toolbar" data-tour="library-search"
      :search-label="t('reading.search-titles-question-prompts-or-passage')">
      <template #heading>
        <p class="page-header-kicker">{{ browseTitle }}</p>
        <h1 id="browse-title">{{ t('reading.reading-library') }}</h1>
      </template>
      <template #search>
        <input
          :value="keyword"
          type="text"
          class="input search-input"
          id="exam-search-input"
          :placeholder="t('reading.search-titles-question-prompts-or-passage')"
          :aria-label="t('reading.search-titles-question-prompts-or-passage')"
          maxlength="160"
          data-index-action="search-exams"
          data-input-action="search-exams"
          data-input-event="keyup"
          @input="$emit('update:keyword', $event.target.value)"
        >
        <button
          type="button"
          class="search-clear-btn"
          id="search-clear-btn"
          :aria-label="t('reading.clear-search')"
          :hidden="!keyword"
          data-index-action="clear-search"
          data-action="clear-exam-search"
          @click="$emit('clear-search', $event)"
        >
          <svg viewBox="0 0 24 24" width="16" height="16" stroke="currentColor" stroke-width="2" fill="none" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
            <line x1="18" y1="6" x2="6" y2="18"></line>
            <line x1="6" y1="6" x2="18" y2="18"></line>
          </svg>
        </button>
      </template>

      <div class="search-row">
        <div class="browse-title-bar">
          <button
            class="btn btn-ghost btn-icon browse-title-trigger"
            id="browse-title-trigger"
            type="button"
            aria-haspopup="true"
            :aria-expanded="browsePreferencePanelOpen ? 'true' : 'false'"
            :title="t('reading.list-preferences')"
            @click="$emit('toggle-browse-preference', $event)"
          >
            <span class="ui-emoji-icon" v-html="icons.book"></span>
            <span class="browse-title-dot" aria-hidden="true"></span>
          </button>
          <div
            class="browse-preference-panel"
            id="browse-preference-panel"
            :hidden="!browsePreferencePanelOpen"
          >
            <label class="browse-preference-option">
              <input
                id="browse-remember-position"
                :checked="browseRememberPosition"
                type="checkbox"
                @change="handleBrowseRememberPositionChange"
              >
              <span class="browse-preference-text">{{ t('reading.remember-list-position') }}</span>
            </label>
          </div>
        </div>
        <slot />
        <div
          class="browse-frequency-filter segmented"
          id="browse-frequency-filter-buttons"
          :aria-label="t('reading.frequency-filters')"
        >
          <button
            v-for="filter in frequencyFilters"
            :key="filter.value"
            class="segmented-item browse-frequency-chip"
            :class="{ active: frequencyFilter === filter.value }"
            type="button"
            :aria-pressed="frequencyFilter === filter.value ? 'true' : 'false'"
            :data-frequency-filter="filter.value"
            data-index-action="filter-frequency"
            :data-action-value="filter.value"
            @click="$emit('toggle-frequency-filter', filter.value)"
          >
            {{ filter.label }}
          </button>
        </div>
        <div class="segmented" :aria-label="t('reading.trending-filters')">
          <button
            type="button"
            class="segmented-item browse-frequency-chip"
            :class="{ active: hotlistOnly }"
            :aria-pressed="hotlistOnly"
            data-hotlist-filter
            @click="$emit('update:hotlistOnly', !hotlistOnly)"
          >{{ t('listening.trending') }}</button>
        </div>
        <div class="browse-sort-wrapper">
          <select
            :value="sortMode"
            id="browse-sort-select"
            class="select browse-sort-select"
            :aria-label="t('reading.library-order')"
            @change="$emit('update:sortMode', $event.target.value)"
          >
            <option value="default">{{ t('reading.default-order') }}</option>
            <option value="hotlist-rank">{{ t('reading.trending-rank') }}</option>
            <option value="frequency-desc">{{ t('reading.frequency-high-to-low') }}</option>
            <option value="difficulty-desc">{{ t('reading.difficulty-high-to-low') }}</option>
          </select>
        </div>
      </div>

      <div v-if="questionKindLabel" class="browse-question-kind" data-reading-question-kind>
        <span>{{ t('reading.question-type') }}{{ questionKindLabel }}</span>
        <button class="btn btn-ghost btn-sm" type="button" @click="$emit('clear-question-kind')">
          {{ t('reading.clear-question-type-filter') }}
        </button>
      </div>
      <p v-if="searchUnavailable" class="reading-search-status" role="status">{{ t('reading.full-text-search-is-unavailable-you') }}</p>
    </LibrarySearchCard>

    <div class="browse-body">
    <MascotState v-if="error" kind="error" :title="error">
      <div class="empty-state-action">
        <button class="btn btn-secondary btn-sm" type="button" @click="$emit('retry-load', $event)">{{ t('history.retry') }}</button>
      </div>
    </MascotState>
    <div v-if="suiteError" class="inline-message inline-message-error" data-reading-suite-error>{{ suiteError }}</div>
    <div id="exam-list-container" class="scroll-region">
      <div id="reading-browse-resumes"></div>
      <div v-if="loading || (searchPending && filteredReadingAssets.length === 0)" class="loading" role="status">
        <div class="spinner"></div>
        <p>{{ loading ? t('reading.loading-questions') : t('reading.searching-the-local-reading-library') }}</p>
      </div>
      <ProviderPrompt v-else-if="!filteredReadingAssets.length && providerPrompt" :state="providerPrompt" />
      <MascotState
        v-else-if="filteredReadingAssets.length === 0"
        :kind="keyword ? 'no-results' : 'empty'"
        class="exam-list-empty"
        :title="t('reading.no-matching-questions')"
        :desc="t('reading.adjust-filters')"
      >
        <div v-if="keyword" class="empty-state-action exam-list-empty-actions">
          <button class="btn btn-secondary exam-list-empty-action" type="button" @click="$emit('clear-search', $event)">{{ t('reading.clear-search') }}</button>
        </div>
      </MascotState>
      <div v-else class="exam-list reading-card-grid">
        <article
          v-for="asset in visibleAssets"
          :key="asset.id"
          class="reading-card exam-item"
          :data-exam-id="asset.id"
          :data-reading-asset-id="asset.id"
          :data-category="categoryOf(asset)"
          :data-pdf-only="asset.pdfOnly ? 'true' : undefined"
        >
          <div class="reading-card__body">
            <div class="reading-card__tags">
              <LibraryAccuracyDot
                v-if="showLibraryMarks(asset)"
                data-reading-manually-done
                data-tour="library-accuracy"
                :accuracy="libraryProgress.get(asset.id)?.averageAccuracy ?? null"
                :attempts="libraryProgress.get(asset.id)?.attemptCount ?? 0"
                :pressed="Boolean(libraryProgress.get(asset.id)?.isManuallyDone)"
                :disabled="flagWrites.has(asset.id)"
                :item-title="asset.title"
                @toggle="$emit('set-library-flag', asset.id, { isManuallyDone: !libraryProgress.get(asset.id)?.isManuallyDone })"
              />
              <span class="tag reading-card__part" :data-part="categoryOf(asset)">{{ categoryOf(asset) }}</span>
              <span v-if="asset.provider" class="tag tag-info">{{ asset.source || t('reading.online-source') }}</span>
              <span v-if="asset.hotlist?.length" class="tag tag-accent" :title="t('listening.jiufen-trending-over-7-days')" data-hotlist-tag>{{ t('listening.trending') }}</span>
              <span v-for="tag in asset.sourceTags || []" :key="tag" class="tag tag-neutral reading-card__source" data-source-tag>{{ tag }}</span>
              <span
                v-if="frequencyTagOf(asset)"
                class="tag"
                :class="frequencyTagOf(asset).cls"
              >{{ frequencyTagOf(asset).label }}</span>
              <span v-if="asset.pdfOnly" class="tag tag-info">PDF</span>
            </div>
            <h4 class="reading-card__title">
              <template v-for="(part, index) in searchParts(asset.title, asset.librarySearchHit?.kind === 'title' ? asset.librarySearchHit.matchText : '')" :key="index">
                <mark v-if="part.highlight">{{ part.text }}</mark><template v-else>{{ part.text }}</template>
              </template>
            </h4>
            <button
              v-if="asset.librarySearchHit && asset.librarySearchHit.kind !== 'title' && !customSuiteDraft"
              class="reading-card__match"
              type="button"
              data-reading-search-hit
              :data-reading-search-locator="asset.librarySearchHit.locator"
              @click="$emit('browse-primary-action', asset)"
            >
              <span class="reading-card__match-label">{{ asset.librarySearchHit.kind === 'passage' ? t('reading.passage') : t('reading.question-prompt') }}</span>
              <span>
                <template v-for="(part, index) in searchParts(asset.librarySearchHit.excerpt, asset.librarySearchHit.matchText)" :key="index">
                  <mark v-if="part.highlight">{{ part.text }}</mark><template v-else>{{ part.text }}</template>
                </template>
              </span>
            </button>
            <div v-if="questionKindTags(asset).length" class="reading-card__kinds">
              <span
                v-for="kind in questionKindTags(asset)"
                :key="kind.key"
                class="reading-card__kind"
                :data-kind="kind.key"
              >{{ kind.label }}</span>
            </div>
          </div>
          <LibraryFavoriteStar
            v-if="showLibraryMarks(asset)"
            class="reading-card__star"
            data-reading-favorite
            data-tour="library-favorite"
            :pressed="Boolean(libraryProgress.get(asset.id)?.isFavorite)"
            :disabled="flagWrites.has(asset.id)"
            :label="asset.title"
            @toggle="$emit('set-library-flag', asset.id, { isFavorite: !libraryProgress.get(asset.id)?.isFavorite })"
          />
          <footer class="reading-card__footer">
            <div class="reading-card__stats"
                v-if="accuracies.get(asset.id) || (!customSuiteDraft && libraryProgress && supportsReadingLibraryProgress(asset))">
              <span
                v-if="accuracies.get(asset.id)"
                class="reading-card__accuracy"
                :title="t('reading.average-accuracy-in-the-jiufen-library')"
                data-reading-average-accuracy
              >{{ t('reading.average-accuracy') }} <strong>{{ accuracies.get(asset.id) }}</strong></span>
              <template v-if="!customSuiteDraft && libraryProgress && supportsReadingLibraryProgress(asset)">
                <span data-reading-attempt-count>{{ t('history.practice') }} <strong>{{ libraryProgress.get(asset.id)?.attemptCount ?? 0 }}</strong> {{ t('reading.attempts-2') }}</span>
                <span data-reading-average-duration :title="t('reading.my-average-time-spent-answering')">{{ t('reading.average-time') }} <strong>{{ formatLibraryPracticeDuration(libraryProgress.get(asset.id)?.averageDurationMs) }}</strong></span>
              </template>
            </div>
            <button
              v-if="asset.pdfOnly && !customSuiteDraft"
              class="btn btn-secondary btn-sm reading-card__cta"
              type="button"
              data-action="pdf"
              :data-exam-id="asset.id"
              :aria-label="t('reading.view-pdf', { p0: (asset.title) })"
              @click="$emit('view-pdf', asset)"
            >
              {{ t('reading.view-pdf-2') }}
            </button>
            <template v-else>
              <button
                v-if="asset.pdfOnly"
                class="btn btn-ghost btn-sm"
                type="button"
                data-action="pdf"
                :data-exam-id="asset.id"
                :aria-label="t('reading.view-pdf', { p0: (asset.title) })"
                @click="$emit('view-pdf', asset)"
              >
                PDF
              </button>
              <button
                class="btn btn-sm reading-card__cta"
                :class="customSuiteDraft ? 'btn-primary' : 'btn-secondary'"
                type="button"
                :disabled="asset.available === false"
                data-action="start"
                :data-exam-id="asset.id"
                :aria-label="`${customSuiteDraft ? t('history.select') : asset.practiceKind === 'material' ? t('reading.start-intensive-reading') : t('listening.start-practice')} ${asset.title}`"
                @click="$emit('browse-primary-action', asset)"
              >
                {{ asset.available === false ? t('listening.access-unavailable') : customSuiteDraft ? (customSuitePickedByCategory[asset.category]?.id === asset.id ? t('reading.selected') : customSuitePickedByCategory[asset.category] ? t('reading.replace', { p0: (asset.category) }) : t('reading.select-this-passage')) : asset.practiceKind === 'material' ? t('reading.start-intensive-reading') : t('listening.start-practice') }}
              </button>
            </template>
          </footer>
        </article>
      </div>
      <div v-if="hasMoreAssets" ref="sentinel" class="reading-card-sentinel" aria-hidden="true"></div>
      <div
        v-if="customSuiteDraft"
        id="custom-suite-selection-bar"
        class="card custom-suite-selection-bar"
        :class="{ 'is-collapsed': selectionCollapsed }"
        data-custom-suite-selection
      >
        <div class="custom-suite-selection-main">
          <strong>{{ t('reading.custom-reading-set') }} {{ Object.keys(customSuitePickedByCategory).length }}/3</strong>
          <button type="button" class="btn-text" :aria-expanded="!selectionCollapsed" aria-controls="custom-suite-slots" @click="selectionCollapsed = !selectionCollapsed">{{ selectionCollapsed ? t('reading.expand-selected-passages') : t('reading.collapse') }}</button>
        </div>
        <div v-show="!selectionCollapsed" id="custom-suite-slots" class="custom-suite-picked-list" :aria-label="t('reading.selected-passages')">
          <span>{{ t('reading.choose-one-passage-per-part-you') }}</span>
          <div
            v-for="category in customSuiteCategories"
            :key="category"
            class="custom-suite-picked-chip"
            :class="{ filled: Boolean(customSuitePickedByCategory[category]) }"
            :data-custom-suite-category="category"
          >
            <button type="button" class="btn-text" @click="$emit('focus-custom-suite', category)">{{ category }} · {{ customSuitePickedByCategory[category]?.title || t('reading.no-selection') }}</button>
            <button v-if="customSuitePickedByCategory[category]" type="button" class="btn-text" :aria-label="t('reading.remove-selected-passage-for', { p0: (category) })" @click="$emit('remove-custom-suite', category)">{{ t('reading.delete') }}</button>
          </div>
        </div>
        <div class="custom-suite-selection-actions">
          <button
            class="btn btn-primary btn-lg"
            type="button"
            data-custom-suite-confirm
            :disabled="!customSuiteReady || creatingSuite"
            @click="$emit('confirm-custom-suite-selection', $event)"
          >
            {{ customSuiteOnline ? t('reading.start-online-practice') : t('reading.start-choose-a-practice-mode') }}
          </button>
          <button
            class="btn btn-secondary btn-lg"
            type="button"
            data-custom-suite-cancel
            :disabled="creatingSuite"
            @click="$emit('cancel-custom-suite-selection', $event)"
          >
            {{ t('reading.cancel-selection') }}
          </button>
        </div>
      </div>
    </div>
    </div>
  </div>
</template>

<script setup>
import { t } from '../../../i18n/index.js'
import { computed, ref } from 'vue'
import MascotState from '@/components/mascot/MascotState.vue'
import { useIncrementalList } from '@/composables/useInfiniteScroll.js'
import { normalizeCategory, normalizeFrequency } from '../browseFilters.js'
import { questionKindTags } from '../readingTags.js'
import { readingAverageAccuracy } from '../../../../../../plug/jiufen/readingCatalog.js'
import { searchParts } from '../readingSearchFocus.js'
import { formatLibraryPracticeDuration } from '@/modules/practice-library/practiceLibraryQueue.js'
import { supportsReadingLibraryProgress } from '../readingLibraryQueue.js'
import LibraryAccuracyDot from '@/components/library/LibraryAccuracyDot.vue'
import ProviderPrompt from '@/components/library/ProviderPrompt.vue'
import LibrarySearchCard from '@/components/library/LibrarySearchCard.vue'
import LibraryFavoriteStar from '@/components/library/LibraryFavoriteStar.vue'

const selectionCollapsed = ref(false)

const props = defineProps({
  providerPrompt: { type: String, default: '' },
  activeView: { type: String, required: true },
  browsePreferencePanelOpen: { type: Boolean, default: false },
  browseRememberPosition: { type: Boolean, default: true },
  browseTitle: { type: String, required: true },
  questionKindLabel: { type: String, default: '' },
  keyword: { type: String, default: '' },
  frequencyFilters: { type: Array, required: true },
  frequencyFilter: { type: String, required: true },
  hotlistOnly: { type: Boolean, default: false },
  sortMode: { type: String, required: true },
  selectedCategory: { type: String, default: 'all' },
  error: { type: String, default: '' },
  suiteError: { type: String, default: '' },
  loading: { type: Boolean, default: false },
  searchPending: { type: Boolean, default: false },
  searchUnavailable: { type: Boolean, default: false },
  filteredReadingAssets: { type: Array, required: true },
  libraryProgress: { type: Map, default: null },
  flagWrites: { type: Set, default: () => new Set() },
  customSuiteDraft: { type: Object, default: null },
  customSuiteCurrentCategory: { type: String, required: true },
  customSuiteCategories: { type: Array, required: true },
  customSuitePickedByCategory: { type: Object, required: true },
  customSuiteReady: { type: Boolean, default: false },
  customSuiteOnline: { type: Boolean, default: false },
  creatingSuite: { type: Boolean, default: false },
  icons: { type: Object, required: true }
})

// Cards render in batches; search results and the custom-set picker render
// everything so a specific card is always reachable.
const filteredAssetsRef = computed(() => props.filteredReadingAssets)
const { visibleItems: visibleAssets, hasMore: hasMoreAssets, sentinel, revealWhere } = useIncrementalList(filteredAssetsRef, {
  resetOn: () => [props.keyword, props.frequencyFilter, props.hotlistOnly, props.sortMode, props.selectedCategory, props.questionKindLabel].join('|'),
  showAll: () => Boolean(props.keyword) || Boolean(props.customSuiteDraft)
})

// Lets the page scroll to a remembered card that sits past the first batch.
defineExpose({ revealAsset: (id) => revealWhere((asset) => asset.id === id) })

const accuracies = computed(() => new Map(props.customSuiteDraft ? [] : props.filteredReadingAssets.map(
  asset => [asset.id, readingAverageAccuracy(asset, props.selectedCategory)]
)))

const FREQUENCY_TAGS = {
  high: { label: t('reading.high-frequency'), cls: 'tag-accent' },
  medium: { label: t('reading.next-highest-frequency'), cls: 'tag-neutral' },
  low: { label: t('reading.low-frequency'), cls: 'tag-neutral' }
}

function showLibraryMarks(asset) {
  return !props.customSuiteDraft && Boolean(props.libraryProgress) && supportsReadingLibraryProgress(asset)
}

function categoryOf(asset) {
  return asset.parts?.length ? asset.parts.join(' / ') : normalizeCategory(asset?.category)
}

function frequencyTagOf(asset) {
  return FREQUENCY_TAGS[normalizeFrequency(asset)] || null
}

const emit = defineEmits([
  'update:browseRememberPosition',
  'update:keyword',
  'update:sortMode',
  'update:hotlistOnly',
  'toggle-browse-preference',
  'persist-browse-preference',
  'clear-question-kind',
  'clear-search',
  'toggle-frequency-filter',
  'retry-load',
  'set-library-flag',
  'browse-primary-action',
  'view-pdf',
  'confirm-custom-suite-selection',
  'cancel-custom-suite-selection',
  'remove-custom-suite',
  'focus-custom-suite'
])

function handleBrowseRememberPositionChange(event) {
  emit('update:browseRememberPosition', Boolean(event?.target?.checked))
  emit('persist-browse-preference', event)
}
</script>

<style scoped>
#custom-suite-selection-bar { position: fixed; right: 24px; bottom: 24px; width: min(390px, calc(100vw - 32px)); z-index: var(--anth-z-overlay); padding: 18px; background: var(--anth-surface-raised, white); border: 1px solid var(--anth-card-border); box-shadow: var(--anth-shadow-2); max-height: 50dvh; overflow: auto; }
#custom-suite-selection-bar .custom-suite-picked-list { display: grid; gap: 12px; }
#custom-suite-selection-bar .custom-suite-selection-main { display: flex; justify-content: space-between; gap: 12px; }
#custom-suite-selection-bar .custom-suite-picked-chip { display: flex; justify-content: space-between; gap: 12px; }
#custom-suite-selection-bar .custom-suite-picked-chip { min-width: 0; width: 100%; padding: 8px 0; }
#custom-suite-selection-bar .btn-text { text-align: left; overflow-wrap: anywhere; white-space: normal; height: auto; min-height: 0; padding-block: 0; }
#custom-suite-selection-bar .custom-suite-picked-chip > button:first-child { min-width: 0; flex: 1; }
#custom-suite-selection-bar .custom-suite-picked-chip > button:last-child:not(:first-child) { flex: none; }
#browse-view:has(#custom-suite-selection-bar) .reading-card-grid { padding-bottom: 280px; }

@media (max-width: 640px) {
  #custom-suite-selection-bar.is-collapsed { padding: 8px 12px; }
  #custom-suite-selection-bar.is-collapsed .custom-suite-selection-main {
    display: flex;
    align-items: center;
  }
  #custom-suite-selection-bar.is-collapsed .custom-suite-selection-actions { display: none; }
}


.browse-question-kind {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: var(--anth-space-2);
  color: var(--anth-ink-muted);
}

#reading-browse-resumes { display: contents; }

/* Browse cards mirror the writing topic cards (TopicManagePage .topic-card). */
.reading-card-grid {
  display: grid;
  grid-template-columns: repeat(auto-fill, minmax(min(300px, 100%), 1fr));
  gap: var(--anth-space-4);
}

.reading-card-sentinel { flex: 0 0 auto; height: var(--anth-space-6); }

.reading-card {
  position: relative;
  /* Off-screen cards skip layout and paint; 190px is a typical card height. */
  content-visibility: auto;
  contain-intrinsic-size: auto 190px;
  display: flex;
  flex-direction: column;
  min-width: 0;
  overflow: hidden;
  border: var(--border-width-thin) solid var(--border-ink);
  border-radius: var(--anth-radius-card);
  background: var(--anth-surface-raised);
  box-shadow: var(--anth-shadow-1);
  transition: transform var(--anth-duration-fast) var(--anth-ease), box-shadow var(--anth-duration-fast) var(--anth-ease);
}

@media (hover: hover) and (pointer: fine) {
  .reading-card:hover { transform: translate(-2px, -2px); box-shadow: var(--shadow-press); }
  .reading-card:hover .reading-card__cta.btn-secondary:not(:disabled) {
    --btn-bg: var(--ink-primary);
    --btn-fg: var(--bg-surface-raised);
  }
}

.reading-card__body {
  display: grid;
  flex: 1 1 auto;
  align-content: start;
  gap: 10px;
  min-width: 0;
  padding: 16px 16px 12px;
}

.reading-card__tags { display: flex; flex-wrap: wrap; align-items: center; gap: 6px; min-width: 0; padding-inline-end: 28px; }
.reading-card__part {
  border: var(--border-width-thin) solid var(--border-ink);
  border-radius: var(--radius-pill);
  background: var(--accent-cobalt);
  color: #FFF;
  font-weight: 800;
  letter-spacing: 0.02em;
}
.reading-card__part[data-part="P2"] { background: var(--accent-grass); }
.reading-card__part[data-part="P3"] { background: var(--accent-mustard); color: var(--ink-primary); }
.reading-card__star { position: absolute; top: 14px; right: var(--anth-space-3); }
.reading-card__source { max-width: 100%; min-height: 20px; height: auto; padding: 2px 8px; line-height: 1.35; white-space: normal; overflow-wrap: anywhere; }

/* Bold crisp sans title as the clear focal anchor of each card. */
.reading-card__title {
  display: -webkit-box;
  margin: 0;
  overflow: hidden;
  color: var(--anth-ink);
  font-family: var(--anth-font-sans);
  font-size: 16.5px;
  font-weight: 700;
  line-height: 1.45;
  letter-spacing: -0.015em;
  overflow-wrap: anywhere;
  -webkit-box-orient: vertical;
  -webkit-line-clamp: 2;
}

.reading-card__kinds { display: flex; flex-wrap: wrap; gap: var(--anth-space-1); min-width: 0; }
.reading-search-status { color: var(--anth-ink-muted); margin: 0; }
.reading-card__match {
  display: grid;
  gap: 4px;
  padding: 10px 12px;
  border: 1px solid var(--anth-card-border);
  border-radius: var(--anth-radius-xs);
  background: transparent;
  color: var(--anth-ink);
  text-align: left;
  font: inherit;
  line-height: 1.45;
  overflow-wrap: anywhere;
  cursor: pointer;
}
.reading-card__match:hover { border-color: var(--anth-rule-strong); }
.reading-card__match-label { color: var(--anth-ink-muted); font-size: var(--anth-text-tag-size); }
.reading-card mark { background: #ffe08a; color: #3b2605; border-radius: 2px; }

/* Question-kind tags: a faint tint per family (choice / judgement /
   completion / matching) — enough to tell apart, never louder than text. */
.reading-card__kind {
  --kind-tint: var(--anth-ink);
  display: inline-flex;
  align-items: center;
  height: 20px;
  padding: 0 var(--anth-space-2);
  border-radius: var(--radius-pill, 999px);
  background: color-mix(in srgb, var(--kind-tint) 10%, transparent);
  color: var(--anth-ink-soft);
  font-size: var(--anth-text-tag-size);
  line-height: 1;
  white-space: nowrap;
}

.reading-card__kind:is([data-kind="single_choice"], [data-kind="multi_choice"]) { --kind-tint: var(--accent-cobalt); }
.reading-card__kind[data-kind="judgement"] { --kind-tint: var(--accent-grass); }
.reading-card__kind[data-kind="completion"] { --kind-tint: var(--accent-mustard); }
.reading-card__kind:is([data-kind="heading_match"], [data-kind="paragraph_match"], [data-kind="matching"]) { --kind-tint: var(--accent-vermilion); }

.reading-card__footer {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: flex-end;
  gap: var(--anth-space-2) var(--anth-space-3);
  margin-top: auto;
  padding: 11px 16px;
  border-top: 1.5px dashed var(--anth-rule-strong);
  background: var(--bg-surface);
}

.browse-sort-select {
  appearance: none;
  -webkit-appearance: none;
  height: 34px;
  padding: 0 34px 0 14px;
  border: var(--border-width-thin) solid var(--border-ink);
  border-radius: var(--radius-pill);
  background-color: var(--bg-surface-raised);
  font-size: var(--anth-text-small-size);
  font-weight: 600;
}

/* PDF stays a quiet secondary action next to the primary select/start button. */
.reading-card__footer .btn-ghost { color: var(--anth-ink-muted); }

.reading-card__stats {
  margin-inline-end: auto;
  color: var(--ink-secondary);
  font-size: 12px;
  font-weight: 500;
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 4px 10px;
}

.reading-card__stats span { white-space: nowrap; }
.reading-card__stats strong {
  color: var(--ink-primary);
  font-weight: 800;
  font-variant-numeric: tabular-nums;
}
</style>
