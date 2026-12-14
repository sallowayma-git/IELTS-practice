<script setup>
import { computed, reactive, ref } from 'vue'
import { useRouter } from 'vue-router'
import MascotState from '@/components/mascot/MascotState.vue'
import { t } from '@/i18n/index.js'
import MemoryOverview from '../memory/MemoryOverview.vue'
import ReviewQueueCard from './ReviewQueueCard.vue'
import { matchBin, redoRoute, reviewRoute, splitQueue } from './reviewQueueModel.js'
import { useReviewQueue } from './useReviewQueue.js'

const PAGE = 10
const router = useRouter()
const { queue, loading, error, load } = useReviewQueue()
const activeBin = ref('')
const laterOpen = ref(false)
const shown = reactive({ queued: PAGE, later: PAGE })

const now = computed(() => (queue.value, Date.now()))
const items = computed(() => queue.value?.items ?? [])
const parts = computed(() => splitQueue(queue.value, now.value))
const keep = list => list.filter(entry => matchBin(entry, activeBin.value, now.value))
const today = computed(() => keep(parts.value.today))
const queued = computed(() => keep(parts.value.queued))
const later = computed(() => keep(parts.value.later))
const filtering = computed(() => activeBin.value !== '')
const finished = computed(() => parts.value.done >= parts.value.goal)
const nothingShown = computed(() => filtering.value && !today.value.length && !queued.value.length && !later.value.length)
const progress = computed(() => t('memory.review-progress', { done: Math.min(parts.value.done, parts.value.goal), goal: parts.value.goal }))

const open = entry => router.push(reviewRoute(entry))
const redo = entry => router.push(redoRoute(entry))
</script>

<template>
  <section class="review-panel" data-review-panel>
    <div v-if="loading" class="review-panel__state" role="status" aria-live="polite" aria-busy="true">
      <span class="review-panel__spinner" aria-hidden="true"></span>
      <p>{{ t('memory.review-loading') }}</p>
    </div>

    <MascotState v-else-if="error" kind="error" class="review-panel__state" role="alert" :title="t('memory.review-load-failed')" :desc="error">
      <div class="empty-state-action">
        <button type="button" class="btn btn-secondary" @click="load()">{{ t('memory.review-retry') }}</button>
      </div>
    </MascotState>

    <MascotState v-else-if="queue && items.length === 0" kind="empty" class="review-panel__state" :title="t('memory.review-empty-title')" :desc="t('memory.review-empty-desc')" />

    <template v-else-if="queue">
      <MemoryOverview
        :reviews="items.map(entry => entry.review)"
        noun="passage"
        :active-bin="activeBin"
        :now="now"
        @select-bin="activeBin = $event"
      />

      <p v-if="nothingShown" class="review-panel__note" role="status">{{ t('memory.review-filtered-empty') }}</p>

      <section v-if="!filtering || today.length" class="review-panel__section" aria-labelledby="review-today-title">
        <header class="review-panel__head">
          <h2 id="review-today-title">{{ t('memory.review-today') }}</h2>
          <span class="review-panel__progress" :class="{ 'is-done': finished }">{{ progress }}</span>
        </header>
        <p v-if="!today.length && !filtering" class="review-panel__note" role="status">
          {{ finished ? t('memory.review-done') : t('memory.review-none-due') }}
        </p>
        <ReviewQueueCard v-for="entry in today" :key="entry.assetId" :entry="entry" :now="now" primary @review="open(entry)" @redo="redo(entry)" />
      </section>

      <section v-if="queued.length" class="review-panel__section" aria-labelledby="review-queued-title">
        <header class="review-panel__head"><h2 id="review-queued-title">{{ t('memory.review-queued') }}</h2></header>
        <ReviewQueueCard v-for="entry in queued.slice(0, shown.queued)" :key="entry.assetId" :entry="entry" :now="now" @review="open(entry)" @redo="redo(entry)" />
        <button v-if="queued.length > shown.queued" type="button" class="btn btn-secondary btn-sm review-panel__more" @click="shown.queued += PAGE">
          {{ t('memory.review-more', { n: Math.min(PAGE, queued.length - shown.queued) }) }}
        </button>
      </section>

      <section v-if="later.length" class="review-panel__section" aria-labelledby="review-later-title">
        <header class="review-panel__head">
          <h2 id="review-later-title">{{ t('memory.review-later') }}</h2>
          <button
            v-if="!filtering"
            type="button"
            class="btn btn-ghost btn-sm"
            :aria-expanded="laterOpen ? 'true' : 'false'"
            @click="laterOpen = !laterOpen"
          >{{ laterOpen ? t('memory.review-hide-later') : t('memory.review-show-later', { n: later.length }) }}</button>
        </header>
        <template v-if="laterOpen || filtering">
          <ReviewQueueCard v-for="entry in later.slice(0, shown.later)" :key="entry.assetId" :entry="entry" :now="now" @review="open(entry)" @redo="redo(entry)" />
          <button v-if="later.length > shown.later" type="button" class="btn btn-secondary btn-sm review-panel__more" @click="shown.later += PAGE">
            {{ t('memory.review-more', { n: Math.min(PAGE, later.length - shown.later) }) }}
          </button>
        </template>
      </section>
    </template>
  </section>
</template>

<style scoped>
.review-panel { display: grid; gap: var(--anth-space-5); min-width: 0; }
.review-panel__section { display: grid; gap: var(--anth-space-3); min-width: 0; }

.review-panel__head { display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: var(--anth-space-2); }
.review-panel__head h2 {
  margin: 0;
  font-family: var(--anth-font-serif);
  font-size: var(--anth-text-h2-size, 21px);
  line-height: var(--anth-text-h2-line, 28px);
}
.review-panel__progress {
  padding: 2px 12px;
  border-radius: var(--anth-radius-chip, 999px);
  background: var(--anth-accent-soft);
  color: var(--anth-accent-ink);
  font-weight: var(--anth-weight-semibold);
  font-variant-numeric: tabular-nums;
}
.review-panel__progress.is-done { background: var(--anth-success-soft); color: var(--anth-success); }
.review-panel__note { margin: 0; color: var(--anth-ink-soft); }
.review-panel__more { justify-self: start; min-height: 40px; }

.review-panel__state {
  display: grid;
  justify-items: center;
  gap: var(--anth-space-3);
  min-height: 180px;
  padding: var(--anth-space-8) var(--anth-space-5);
  text-align: center;
}
.review-panel__spinner {
  width: 18px;
  height: 18px;
  border: 1.5px solid var(--anth-rule-strong);
  border-top-color: var(--anth-accent);
  border-radius: 50%;
  animation: review-spin 0.9s linear infinite;
}
@keyframes review-spin { to { transform: rotate(1turn); } }
@media (prefers-reduced-motion: reduce) { .review-panel__spinner { animation: none; } }
</style>
