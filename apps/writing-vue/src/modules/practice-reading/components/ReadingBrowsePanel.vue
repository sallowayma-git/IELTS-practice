<template>
  <div id="browse-view" :class="['view', 'hero-section', { active: activeView === 'browse' }]" data-reading-browse>
    <LibrarySearchCard class="browse-toolbar" data-tour="library-search"
      :search-label="t('reading.search-titles-question-prompts-or-passage')">
      <template #heading>
        <p class="page-header-kicker">{{ t('reading.library-reading') }}</p>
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

      <LibraryToolbar
        :label="t('reading.library-filters')"
        :filters="filters"
        :favorite="favorite"
        :hotlist="hotlist"
        :extra-active="questionKindLabel ? 1 : 0"
        :count="loading || error ? '' : t('reading.count-passages', { p0: filteredReadingAssets.length })"
        :suite="customSuiteDraft ? null : {}"
        @reset="$emit('reset-filters')"
        @suite="$emit('open-suite')"
      >
        <template #filters-extra><slot name="filters-extra" /></template>
        <template #sort>
          <div class="browse-sort-wrapper">
            <select
              :value="hotlist.pressed ? 'hotlist-rank' : sortMode"
              :disabled="hotlist.pressed"
              id="browse-sort-select"
              class="select"
              :aria-label="t('reading.library-order')"
              @change="$emit('update:sortMode', $event.target.value)"
            >
              <option value="default">{{ t('reading.default-order') }}</option>
              <option value="hotlist-rank">{{ t('reading.trending-rank') }}</option>
              <option value="frequency-desc">{{ t('reading.frequency-high-to-low') }}</option>
              <option value="difficulty-desc">{{ t('reading.difficulty-high-to-low') }}</option>
            </select>
          </div>
        </template>
        <template #options="{ compact }">
          <div class="browse-title-bar">
            <button
              v-if="!compact"
              class="btn btn-ghost btn-icon browse-title-trigger"
              id="browse-title-trigger"
              type="button"
              aria-haspopup="true"
              :aria-expanded="browsePreferencePanelOpen ? 'true' : 'false'"
              :aria-label="t('reading.list-preferences')"
              :title="t('reading.list-preferences')"
              @click="$emit('toggle-browse-preference', $event)"
            >
              <span class="ui-emoji-icon" v-html="icons.book"></span>
              <span class="browse-title-dot" aria-hidden="true"></span>
            </button>
            <div
              class="browse-preference-panel"
              :class="{ 'is-inline': compact }"
              id="browse-preference-panel"
              :hidden="!compact && !browsePreferencePanelOpen"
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
        </template>
        <slot />

        <div v-if="questionKindLabel" class="browse-question-kind" data-reading-question-kind>
          <span>{{ t('reading.question-type') }}{{ questionKindLabel }}</span>
          <button class="btn btn-ghost btn-sm" type="button" @click="$emit('clear-question-kind')">
            {{ t('reading.clear-question-type-filter') }}
          </button>
        </div>
      </LibraryToolbar>
      <slot name="status" />
      <p v-if="hotlist.pressed && hotlistSkipped" class="reading-search-status" role="status">{{ t('listening.trending-recall-skipped') }}</p>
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
      <div v-else class="exam-list library-card-grid">
        <LibraryAssetCard
          v-for="asset in visibleAssets"
          :key="asset.id"
          class="reading-card exam-item"
          activity="reading"
          :asset="asset"
          :data-exam-id="asset.id"
          :data-pdf-only="asset.pdfOnly ? 'true' : undefined"
          :parts="asset.parts?.length ? asset.parts : [normalizeCategory(asset.category)]"
          :selected-part="selectedCategory"
          :source="asset.provider ? asset.source || t('reading.online-source') : ''"
          :show-rank="hotlist.pressed"
          :selecting="Boolean(customSuiteDraft)"
          :highlight="asset.librarySearchHit?.kind === 'title' ? asset.librarySearchHit.matchText : ''"
          :kinds="questionKindTags(asset)"
          :progress="showLibraryMarks(asset) ? libraryProgress.get(asset.id) || {} : null"
          :flags-disabled="flagWrites.has(asset.id)"
          @set-flag="(id, patch) => $emit('set-library-flag', id, patch)"
        >
          <template #tags>
            <span v-if="frequencyTagOf(asset)" class="tag" :class="frequencyTagOf(asset).cls">{{ frequencyTagOf(asset).label }}</span>
            <span v-if="asset.pdfOnly" class="tag tag-info">PDF</span>
          </template>
          <template #match>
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
          </template>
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
              :disabled="asset.available === false || (Boolean(customSuiteDraft) && creatingSuite)"
              data-action="start"
              :data-exam-id="asset.id"
              :aria-label="`${customSuiteDraft ? t('history.select') : asset.practiceKind === 'material' ? t('reading.start-intensive-reading') : t('listening.start-practice')} ${asset.title}`"
              @click="$emit('browse-primary-action', asset)"
            >
              {{ asset.available === false ? t('listening.access-unavailable') : customSuiteDraft ? pickLabel(asset) : asset.practiceKind === 'material' ? t('reading.start-intensive-reading') : t('listening.start-practice') }}
            </button>
          </template>
        </LibraryAssetCard>
      </div>
      <div v-if="hasMoreAssets" ref="sentinel" class="reading-card-sentinel" aria-hidden="true"></div>
      <slot name="suite-bar" />
    </div>
    </div>
  </div>
</template>

<script setup>
import { t } from '../../../i18n/index.js'
import { computed } from 'vue'
import MascotState from '@/components/mascot/MascotState.vue'
import { useIncrementalList } from '@/composables/useInfiniteScroll.js'
import { normalizeCategory, normalizeFrequency } from '../browseFilters.js'
import { questionKindTags } from '../readingTags.js'
import { searchParts } from '../readingSearchFocus.js'
import { supportsReadingLibraryProgress } from '../readingLibraryQueue.js'
import LibraryAssetCard from '@/components/library/LibraryAssetCard.vue'
import ProviderPrompt from '@/components/library/ProviderPrompt.vue'
import LibrarySearchCard from '@/components/library/LibrarySearchCard.vue'
import LibraryToolbar from '@/components/library/LibraryToolbar.vue'

const props = defineProps({
  providerPrompt: { type: String, default: '' },
  activeView: { type: String, required: true },
  browsePreferencePanelOpen: { type: Boolean, default: false },
  browseRememberPosition: { type: Boolean, default: true },
  questionKindLabel: { type: String, default: '' },
  keyword: { type: String, default: '' },
  // LibraryToolbar descriptors, owned by the page.
  filters: { type: Object, required: true },
  favorite: { type: Object, default: null },
  hotlist: { type: Object, required: true },
  hotlistSkipped: { type: Boolean, default: false },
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
  pickLabel: { type: Function, required: true },
  creatingSuite: { type: Boolean, default: false },
  icons: { type: Object, required: true }
})

// Cards render in batches; search results and the custom-set picker render
// everything so a specific card is always reachable.
const filteredAssetsRef = computed(() => props.filteredReadingAssets)
const { visibleItems: visibleAssets, hasMore: hasMoreAssets, sentinel, revealWhere } = useIncrementalList(filteredAssetsRef, {
  resetOn: () => [props.keyword, props.filters.frequency.value, props.hotlist.pressed, props.sortMode, props.selectedCategory, props.questionKindLabel].join('|'),
  showAll: () => Boolean(props.keyword) || Boolean(props.customSuiteDraft)
})

// Lets the page scroll to a remembered card that sits past the first batch.
defineExpose({ revealAsset: (id) => revealWhere((asset) => asset.id === id) })

const FREQUENCY_TAGS = {
  high: { label: t('reading.high-frequency'), cls: 'tag-accent' },
  medium: { label: t('reading.next-highest-frequency'), cls: 'tag-neutral' },
  low: { label: t('reading.low-frequency'), cls: 'tag-neutral' }
}

function showLibraryMarks(asset) {
  return !props.customSuiteDraft && Boolean(props.libraryProgress) && supportsReadingLibraryProgress(asset)
}

function frequencyTagOf(asset) {
  return FREQUENCY_TAGS[normalizeFrequency(asset)] || null
}

const emit = defineEmits([
  'update:browseRememberPosition',
  'update:keyword',
  'update:sortMode',
  'toggle-browse-preference',
  'persist-browse-preference',
  'clear-question-kind',
  'clear-search',
  'retry-load',
  'set-library-flag',
  'browse-primary-action',
  'view-pdf',
  'reset-filters',
  'open-suite'
])

function handleBrowseRememberPositionChange(event) {
  emit('update:browseRememberPosition', Boolean(event?.target?.checked))
  emit('persist-browse-preference', event)
}
</script>

<style scoped>
.browse-question-kind {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: var(--anth-space-2);
  color: var(--anth-ink-muted);
}

#reading-browse-resumes { display: contents; }

.reading-card-sentinel { flex: 0 0 auto; height: var(--anth-space-6); }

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
.reading-card__match mark { background: #ffe08a; color: #3b2605; border-radius: 2px; }
</style>
