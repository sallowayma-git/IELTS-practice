<template>
  <article class="library-card" :data-category="parts.join(' / ')" v-bind="marker('asset-id', asset.id)">
    <div class="library-card__body">
      <div class="library-card__tags">
        <LibraryAccuracyDot
          v-if="progress"
          v-bind="marker('manually-done')"
          :data-tour="activity === 'reading' ? 'library-accuracy' : undefined"
          :accuracy="progress.averageAccuracy ?? null"
          :attempts="progress.attemptCount ?? 0"
          :pressed="Boolean(progress.isManuallyDone)"
          :disabled="flagsDisabled"
          :item-title="title"
          @toggle="$emit('set-flag', asset.id, { isManuallyDone: !progress.isManuallyDone })"
        />
        <span v-for="part in parts" :key="part" class="tag library-card__part" :data-part="part">{{ part }}</span>
        <span v-if="source" class="tag tag-info">{{ source }}</span>
        <span v-if="asset.hotlist?.length" class="tag tag-accent" :title="t('listening.jiufen-trending-over-7-days')" data-hotlist-tag>{{ t('listening.trending') }}{{ hotlistRankLabel(asset, selectedPart, showRank) }}</span>
        <span v-for="tag in asset.sourceTags" :key="tag" class="tag tag-neutral library-card__source" data-source-tag>{{ tag }}</span>
        <slot name="tags" />
      </div>
      <h2 class="library-card__title" :title="title">
        <template v-for="(part, index) in searchParts(title, highlight)" :key="index">
          <mark v-if="part.highlight">{{ part.text }}</mark><template v-else>{{ part.text }}</template>
        </template>
      </h2>
      <slot name="match" />
      <div v-if="kinds.length" class="library-card__kinds">
        <span v-for="kind in kinds" :key="kind.key" class="library-card__kind" :data-kind="kind.key">{{ kind.label }}</span>
      </div>
    </div>
    <LibraryFavoriteStar
      v-if="progress"
      class="library-card__star"
      v-bind="marker('favorite')"
      :data-tour="activity === 'reading' ? 'library-favorite' : undefined"
      :pressed="Boolean(progress.isFavorite)"
      :disabled="flagsDisabled"
      :label="title"
      @toggle="$emit('set-flag', asset.id, { isFavorite: !progress.isFavorite })"
    />
    <footer class="library-card__footer">
      <div v-if="!selecting && (accuracy || progress)" class="library-card__stats">
        <span v-if="accuracy" :title="t('reading.average-accuracy-in-the-jiufen-library')" v-bind="marker('average-accuracy')">
          {{ t('reading.average-accuracy') }} <strong>{{ accuracy }}</strong>
        </span>
        <template v-if="progress">
          <span v-bind="marker('attempt-count')">{{ t('history.practice') }} <strong>{{ progress.attemptCount ?? 0 }}</strong> {{ t('reading.attempts-2') }}</span>
          <span v-bind="marker('average-duration')" :title="t('reading.my-average-time-spent-answering')">{{ t('reading.average-time') }} <strong>{{ formatLibraryPracticeDuration(progress.averageDurationMs) }}</strong></span>
        </template>
      </div>
      <slot />
    </footer>
  </article>
</template>

<script setup>
import { computed } from 'vue'
import { t } from '@/i18n/index.js'
import { searchParts } from '@/modules/practice-reading/readingSearchFocus.js'
import { formatLibraryPracticeDuration } from '@/modules/practice-library/practiceLibraryQueue.js'
import { catalogAverageAccuracy, hotlistRankLabel } from '../../../../../plug/jiufen/hotlist.js'
import LibraryAccuracyDot from './LibraryAccuracyDot.vue'
import LibraryFavoriteStar from './LibraryFavoriteStar.vue'

const props = defineProps({
  activity: { type: String, required: true },
  asset: { type: Object, required: true },
  parts: { type: Array, required: true },
  selectedPart: { type: String, default: 'all' },
  source: { type: String, default: '' },
  showRank: Boolean,
  selecting: Boolean,
  highlight: { type: String, default: '' },
  kinds: { type: Array, required: true },
  progress: { type: Object, default: null },
  flagsDisabled: Boolean
})
defineEmits(['set-flag'])

const title = computed(() => props.asset.title || t(props.activity === 'listening' ? 'listening.untitled-listening-set' : 'history.untitled'))
const accuracy = computed(() => catalogAverageAccuracy(props.asset, props.selectedPart))
const marker = (name, value = '') => ({ [`data-${props.activity}-${name}`]: value })
</script>

<style>
.library-card-grid {
  display: grid;
  grid-template-columns: repeat(auto-fill, minmax(min(300px, 100%), 1fr));
  gap: var(--anth-space-4);
  flex: none;
}

.library-card-grid:has(~ .custom-suite-selection-bar) { padding-bottom: min(420px, 55dvh); }
</style>

<style scoped>
.library-card {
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
  .library-card:hover { transform: translate(-2px, -2px); box-shadow: var(--shadow-press); }
  .library-card:hover .library-card__footer :deep(.btn-secondary:not(:disabled)) {
    --btn-bg: var(--ink-primary);
    --btn-fg: var(--bg-surface-raised);
  }
}

.library-card__body {
  display: grid;
  flex: 1 1 auto;
  align-content: start;
  gap: 10px;
  min-width: 0;
  padding: 16px 16px 12px;
}

.library-card__tags { display: flex; flex-wrap: wrap; align-items: center; gap: 6px; min-width: 0; padding-inline-end: 28px; }
.library-card__tags :deep(.tag) { max-width: 100%; height: auto; white-space: normal; overflow-wrap: anywhere; }
.library-card__part {
  border: var(--border-width-thin) solid var(--border-ink);
  border-radius: var(--radius-pill);
  background: var(--accent-cobalt);
  color: #FFF;
  font-weight: 800;
  letter-spacing: 0.02em;
}
.library-card__part[data-part="P2"] { background: var(--accent-grass); }
.library-card__part[data-part="P3"] { background: var(--accent-mustard); color: var(--ink-primary); }
.library-card__part[data-part="P4"] { background: var(--accent-vermilion); }
.library-card__star { position: absolute; top: 14px; right: var(--anth-space-3); }
.library-card__source { max-width: 100%; min-height: 20px; height: auto; padding: 2px 8px; line-height: 1.35; white-space: normal; overflow-wrap: anywhere; }

/* Bold crisp sans title as the clear focal anchor of each card. */
.library-card__title {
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

.library-card__kinds { display: flex; flex-wrap: wrap; gap: var(--anth-space-1); min-width: 0; }

/* Question-kind tags: a faint tint per family (choice / judgement /
   completion / matching) — enough to tell apart, never louder than text. */
.library-card__kind {
  --kind-tint: var(--anth-ink);
  display: inline-flex;
  align-items: center;
  min-height: 20px;
  max-width: 100%;
  padding: 2px var(--anth-space-2);
  border-radius: var(--radius-pill, 999px);
  background: color-mix(in srgb, var(--kind-tint) 10%, transparent);
  color: var(--anth-ink-soft);
  font-size: var(--anth-text-tag-size);
  line-height: 1.2;
  overflow-wrap: anywhere;
}

.library-card__kind:is([data-kind="single_choice"], [data-kind="multi_choice"]) { --kind-tint: var(--accent-cobalt); }
.library-card__kind[data-kind="judgement"] { --kind-tint: var(--accent-grass); }
.library-card__kind:is([data-kind="completion"], [data-kind$="_completion"]) { --kind-tint: var(--accent-mustard); }
.library-card__kind:is([data-kind="heading_match"], [data-kind="paragraph_match"], [data-kind="matching"]) { --kind-tint: var(--accent-vermilion); }

.library-card__footer {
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

.library-card__stats {
  margin-inline-end: auto;
  color: var(--ink-secondary);
  font-size: 12px;
  font-weight: 500;
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 4px 10px;
}

.library-card__stats span { overflow-wrap: anywhere; }
.library-card__stats strong {
  color: var(--ink-primary);
  font-weight: 800;
  font-variant-numeric: tabular-nums;
}

.library-card mark { background: #ffe08a; color: #3b2605; border-radius: 2px; }
.library-card__footer :deep(.btn-ghost) { color: var(--anth-ink-muted); }
</style>
