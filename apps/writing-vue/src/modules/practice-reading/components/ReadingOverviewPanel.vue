<template>
  <section class="card dash-start" aria-labelledby="dash-start-title" data-reading-overview>
    <div class="panel-header">
      <h3 id="dash-start-title" class="dash-start__title"><span class="dash-start__dot" aria-hidden="true"></span>{{ t('listening.start-practice') }}</h3>
      <span class="section-meta">{{ t('reading.reading-by-passage-writing-by-task') }}</span>
    </div>
    <p class="dash-group-label">{{ t('reading.reading') }}</p>
    <div class="list category-grid" id="category-overview">
      <div
        v-for="entry in readingCategoryEntries"
        :key="entry.category"
        class="list-row category-card"
        :data-reading-category-card="entry.category"
      >
        <div class="list-row-lead category-icon" aria-hidden="true">{{ entry.category }}</div>
        <div class="list-row-main category-main">
          <span class="list-row-title category-title">{{ passageNames[entry.category] || entry.category }}</span>
          <span :class="['category-meta', { 'is-pending': entry.total === null }]">{{ entry.total === null ? '—' : t('reading.passages', { p0: (entry.total) }) }}</span>
        </div>
        <div class="list-row-trail category-actions">
          <button
            class="btn btn-ghost btn-sm btn-text"
            type="button"
            data-action="browse-category"
            :data-category="entry.category"
            data-type="reading"
            @click="$emit('browse-category', entry.category, 'reading')"
          >
            {{ t('reading.browse') }}
          </button>
          <button
            class="btn btn-secondary btn-sm"
            type="button"
            data-action="start-random-practice"
            :data-category="entry.category"
            data-type="reading"
            @click="$emit('start-random-practice', entry.category, 'reading')"
          >
            {{ t('reading.random-practice') }}
          </button>
        </div>
      </div>
    </div>
    <p class="dash-group-label">{{ t('reading.writing') }}</p>
    <div class="list category-grid" data-writing-grid>
      <div
        v-for="entry in writingEntries"
        :key="entry.type"
        class="list-row category-card"
        :data-writing-card="entry.type"
      >
        <div class="list-row-lead category-icon" aria-hidden="true">{{ entry.label }}</div>
        <div class="list-row-main category-main">
          <span class="list-row-title category-title">{{ entry.title }}</span>
        </div>
        <div class="list-row-trail category-actions">
          <button
            class="btn btn-ghost btn-sm btn-text"
            type="button"
            data-action="browse-writing"
            :data-type="entry.type"
            @click="$emit('browse-writing', entry.type)"
          >
            {{ t('reading.browse') }}
          </button>
          <button
            class="btn btn-secondary btn-sm"
            type="button"
            data-action="random-writing"
            :data-type="entry.type"
            @click="$emit('random-writing', entry.type)"
          >
            {{ t('reading.draw-a-random-question') }}
          </button>
        </div>
      </div>
    </div>
    <MascotState v-if="error" kind="error" data-reading-library-error :title="error">
      <div class="empty-state-action">
        <button class="btn btn-secondary btn-sm" type="button" @click="$emit('retry-load', $event)">{{ t('history.retry') }}</button>
      </div>
    </MascotState>
    <div v-if="suiteError" class="inline-message inline-message-error" data-reading-suite-error>{{ suiteError }}</div>
  </section>
</template>

<script setup>
import { t } from '../../../i18n/index.js'
import { computed } from 'vue'
import MascotState from '@/components/mascot/MascotState.vue'
const passageNames = computed(() => ({
  P1: t('reading.first-passage'), P2: t('reading.second-passage'), P3: t('reading.third-passage')
}))

defineProps({
  readingCategoryEntries: { type: Array, required: true },
  writingEntries: { type: Array, default: () => [] },
  error: { type: String, default: '' },
  suiteError: { type: String, default: '' }
})

defineEmits(['browse-category', 'start-random-practice', 'retry-load', 'browse-writing', 'random-writing'])
</script>

<style scoped>
/* Rows sit on the card surface: no inner box, hairline between rows only. */
.dash-start {
  padding-bottom: var(--anth-space-4);
}

.dash-start .list {
  border: 0;
  border-radius: 0;
  background: transparent;
  box-shadow: none;
  overflow: visible;
}

.dash-start .category-card {
  grid-template-columns: 44px minmax(0, 1fr) auto;
  min-height: 0;
  padding: 10px 10px;
  border-radius: 14px;
  background: transparent;
  transition: background-color 140ms ease;
}

.dash-start .category-card:hover {
  background: var(--wash-cobalt);
}

.dash-start [data-writing-card]:hover {
  background: var(--wash-vermilion);
}

/* Activity badge: reading = cobalt, writing = vermilion. */
.dash-start .category-icon {
  display: grid;
  width: 40px;
  height: 40px;
  place-items: center;
  border: var(--border-width-thin) solid var(--border-ink);
  border-radius: 12px;
  background: var(--accent-cobalt);
  box-shadow: var(--shadow-sm);
  color: var(--anth-ink-inverse);
  font-size: 15px;
  font-weight: 800;
  line-height: 1;
}

.dash-start [data-writing-card] .category-icon {
  background: var(--accent-vermilion);
}

.dash-start .category-title {
  font-weight: 700;
}

.dash-start__title {
  display: inline-flex;
  align-items: center;
  gap: 9px;
}

.dash-start__dot {
  width: 11px;
  height: 11px;
  border: 1.5px solid var(--border-ink);
  border-radius: 50%;
  background: var(--accent-vermilion);
  flex: none;
}

.dash-start > .panel-header h3 {
  font-family: var(--anth-font-sans);
  font-size: 20px;
  font-weight: 800;
  letter-spacing: -0.02em;
}

.dash-start .category-main {
  flex-direction: row;
  align-items: baseline;
  column-gap: var(--anth-space-2);
  min-width: 0;
}

/* Group labels: tiny muted captions that split reading rows from writing rows. */
.dash-start .dash-group-label {
  margin: var(--anth-space-3) 0 0;
  color: var(--anth-ink);
  font-weight: 700;
  font-size: var(--anth-text-caption-size);
}

.dash-start .category-meta {
  flex: none;
  color: var(--anth-ink-muted);
  font-size: var(--anth-text-small-size);
  white-space: nowrap;
}

.dash-start .category-meta.is-pending {
  color: var(--anth-ink-faint);
}

.dash-start .category-actions {
  flex-wrap: nowrap;
  gap: var(--anth-space-2);
}

@media (max-width: 520px) {
  .dash-start {
    padding: var(--anth-space-4);
  }

  .dash-start .category-card {
    grid-template-columns: 44px minmax(0, 1fr);
  }

  .dash-start .category-actions {
    grid-column: 2;
    justify-self: start;
  }
}
</style>
