<template>
  <div
    class="card history-card history-row"
    :class="{ 'is-selecting': selecting, 'is-selected': selected }"
    :data-history-id="record.id"
    :data-history-activity="record.activity"
    :role="selecting ? 'checkbox' : 'link'"
    :aria-checked="selecting ? String(selected) : undefined"
    :aria-label="selecting ? t('history.select-record', { p0: (record.title) }) : undefined"
    tabindex="0"
    @click="activate"
    @keydown.enter.prevent="activate"
    @keydown.space.prevent="activate"
  >
    <div class="history-card__body">
      <div class="history-card__top">
        <div class="history-card__tags">
          <input
            v-if="selecting"
            class="history-card__check"
            type="checkbox"
            tabindex="-1"
            aria-hidden="true"
            :checked="selected"
          />
          <span class="tag history-row__kind" :class="[record.kind, kindTone]">{{ activityLabel(record.activity) }}</span>
          <span v-if="detail" class="tag tag-neutral">{{ detail }}</span>
        </div>

        <div class="history-row__score">
          <span class="history-row__score-value t-num" :class="toneClass">{{ record.score.display }}</span>
          <span class="history-row__label">{{ record.score.label }}</span>
        </div>
      </div>

      <h3 class="history-row__title">{{ record.title }}</h3>
      <div class="history-row__bottom">
        <p class="history-row__meta t-num">{{ timeLine }}</p>
        <span v-if="!selecting" class="history-card__open">
          {{ record.raw?.suiteId && record.id === record.raw.suiteId ? (record.status === 'active' ? t('history.continue-practice') : t('history.review-full-set-2')) : t('history.view-details') }} →
        </span>
      </div>
    </div>
  </div>
</template>

<script setup>
import { t } from '../../../i18n/index.js'
import { computed } from 'vue'
import { activityLabel, recordDetail, recordTimeLine, scoreTone } from '../records.js'

const props = defineProps({
  record: { type: Object, required: true },
  selecting: { type: Boolean, default: false },
  selected: { type: Boolean, default: false }
})
const emit = defineEmits(['open', 'toggle'])

const ACTIVITY_TONE = { reading: 'tag-success', writing: 'tag-info', listening: 'tag-warning' }
const kindTone = computed(() => ACTIVITY_TONE[props.record.activity] || 'tag-neutral')
const detail = computed(() => recordDetail(props.record))
const timeLine = computed(() => recordTimeLine(props.record))
const toneClass = computed(() => {
  const tone = scoreTone(props.record)
  return tone ? `is-${tone}` : ''
})

function activate() {
  if (props.selecting) emit('toggle', props.record.id)
  else emit('open', props.record)
}
</script>

<style scoped>
/* Record cards mirror the library cards (ReadingBrowsePanel .reading-card). */
.atlas-paper .history-card.history-row {
  position: relative;
  display: flex;
  flex-direction: column;
  min-width: 0;
  padding: 0;
  overflow: hidden;
  border: var(--border-width-thin) solid var(--border-ink);
  border-radius: var(--anth-radius-card);
  background: var(--anth-surface-raised);
  box-shadow: var(--anth-shadow-1);
  cursor: pointer;
  transition: transform var(--anth-duration-fast) var(--anth-ease), box-shadow var(--anth-duration-fast) var(--anth-ease), background-color var(--anth-duration-fast) var(--anth-ease);
}

.atlas-paper .history-card.history-row::before {
  position: absolute;
  inset: 0 auto 0 0;
  width: 5px;
  background: var(--accent-cobalt);
  content: "";
}
.atlas-paper .history-card.history-row[data-history-activity="writing"]::before { background: var(--accent-vermilion); }
.atlas-paper .history-card.history-row[data-history-activity="listening"]::before { background: var(--accent-grass); }

@media (hover: hover) and (pointer: fine) {
  .atlas-paper .history-card.history-row:hover {
    transform: translate(-2px, -2px);
    box-shadow: var(--shadow-press);
  }
}

.atlas-paper .history-card.history-row:focus-visible {
  outline: 2px solid var(--anth-accent-ring);
  outline-offset: 2px;
}

/* Selection: the accent outline replaces the hover lift. */
.atlas-paper .history-card.history-row.is-selected {
  border-color: var(--anth-accent);
  box-shadow: 0 0 0 1px var(--anth-accent), var(--anth-shadow-1);
}

.history-card__body {
  display: grid;
  flex: 1 1 auto;
  align-content: start;
  gap: 10px;
  min-width: 0;
  padding: 14px 16px 14px 20px;
}

.history-card__top {
  display: flex;
  align-items: flex-start;
  justify-content: space-between;
  gap: var(--anth-space-2);
  min-width: 0;
}

.history-card__tags {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 6px;
  min-width: 0;
}

.history-row__kind {
  border: var(--border-width-thin) solid var(--border-ink);
  border-radius: var(--radius-pill);
  background: var(--accent-cobalt);
  color: var(--atlas-ink-on-bright, #FFF);
  font-weight: 700;
}
.history-card[data-history-activity="writing"] .history-row__kind { background: var(--accent-vermilion); }
.history-card[data-history-activity="listening"] .history-row__kind { background: var(--accent-grass); }

.history-card__check {
  width: 16px;
  height: 16px;
  margin: 0 var(--anth-space-1) 0 0;
  accent-color: var(--anth-accent);
  pointer-events: none;
}

/* Score block: the figure is the card's loudest element after the title. */
.history-row__score {
  display: grid;
  flex-shrink: 0;
  justify-items: end;
  min-width: 0;
  justify-self: end;
}

.history-row__score-value {
  color: var(--anth-ink-strong);
  font-family: var(--anth-font-sans);
  font-size: 26px;
  font-weight: 800;
  line-height: 1;
  letter-spacing: -0.03em;
}

.history-row__score-value.is-success { color: var(--anth-success); }
.history-row__score-value.is-warning { color: var(--anth-warning); }
.history-row__score-value.is-danger { color: var(--anth-danger); }

.history-row__label {
  color: var(--anth-ink-muted);
  font-size: var(--anth-text-caption-size);
  letter-spacing: var(--anth-tracking-caption);
  text-transform: uppercase;
}

/* Serif prose, two lines at most; a long title wraps instead of clipping. */
.atlas-paper .history-row__title {
  display: -webkit-box;
  margin: 0;
  overflow: hidden;
  color: var(--anth-ink);
  font-family: var(--anth-font-sans);
  font-size: 16px;
  font-weight: 700;
  line-height: 1.45;
  overflow-wrap: anywhere;
  -webkit-box-orient: vertical;
  -webkit-line-clamp: 2;
}

.history-row__bottom {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
  margin-top: auto;
  padding-top: 8px;
  border-top: 1.5px dashed var(--anth-rule);
}

.history-row__meta {
  margin: 0;
  color: var(--anth-ink-muted);
  font-size: 12.5px;
}

.history-card__open {
  color: var(--ink-primary);
  font-size: 12.5px;
  font-weight: 700;
  white-space: nowrap;
  transition: color 120ms ease, transform 120ms ease;
}

.history-card.history-row:hover .history-card__open {
  color: var(--accent-vermilion);
  transform: translateX(2px);
}

@media (prefers-reduced-motion: reduce) {
  .atlas-paper .history-card.history-row {
    transition: none;
  }
}
</style>
