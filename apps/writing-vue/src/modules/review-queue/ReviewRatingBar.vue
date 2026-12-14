<script setup>
import { computed, ref } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import { formatUiError, t } from '@/i18n/index.js'
import { returnToHistory } from '../history/return.js'
import { binLabel } from '../memory/memoryBins.js'
import { daysUntilDue } from '../memory/memoryModel.js'
import { nextDueEntry, reviewRoute } from './reviewQueueModel.js'
import { useReviewQueue } from './useReviewQueue.js'

// Weakest to strongest, the order of the stored grades.
const GRADES = [0, 1, 2, 3]

const props = defineProps({ assetId: { type: String, required: true } })
const route = useRoute()
const router = useRouter()
const { queue, error, saving, load, rate } = useReviewQueue()
const failure = ref('')

const entry = computed(() => queue.value?.items.find(item => item.assetId === props.assetId) ?? null)
const next = computed(() => (queue.value ? nextDueEntry(queue.value, props.assetId) : null))
const rated = computed(() => entry.value?.ratedToday != null)
// The server caps a rating at Good when the passage was only looked at.
const capped = computed(() => rated.value && entry.value.review.lastGrade < entry.value.ratedToday)

const status = computed(() => {
  const { review } = entry.value
  const grade = binLabel(review.lastGrade)
  const days = daysUntilDue(review)
  if (days > 1) return t('memory.rate-done-later', { grade, days })
  return t(days === 1 ? 'memory.rate-done-tomorrow' : 'memory.rate-done-today', { grade })
})

async function save(grade) {
  failure.value = ''
  try {
    await rate(props.assetId, grade)
  } catch (cause) {
    failure.value = t('memory.rate-failed', { message: formatUiError(cause) })
  }
}

const goNext = () => router.push(reviewRoute(next.value))
const goBack = () => { if (!returnToHistory(router, route)) router.push({ name: 'History', query: { section: 'review' } }) }
</script>

<template>
  <section v-if="entry || error" class="rating-bar" data-review-rating :aria-busy="saving ? 'true' : 'false'">
    <p v-if="error" class="rating-bar__error" role="alert">
      {{ error }}
      <button type="button" class="rating-bar__button" @click="load()">{{ t('memory.review-retry') }}</button>
    </p>

    <template v-else-if="!rated">
      <h2 id="rating-bar-question" class="rating-bar__question">{{ t('memory.rate-question') }}</h2>
      <div class="rating-bar__grades" role="group" aria-labelledby="rating-bar-question">
        <button
          v-for="grade in GRADES"
          :key="grade"
          type="button"
          class="rating-bar__button"
          :disabled="saving"
          @click="save(grade)"
        >{{ binLabel(grade) }}</button>
      </div>
    </template>

    <template v-else>
      <p class="rating-bar__status" role="status">
        <span>{{ status }}</span>
        <button type="button" class="rating-bar__button" :disabled="saving" @click="save(null)">{{ t('memory.rate-undo') }}</button>
      </p>
      <div class="rating-bar__next">
        <button v-if="next" type="button" class="rating-bar__button is-primary" :disabled="saving" @click="goNext">{{ t('memory.rate-next') }}</button>
        <button type="button" class="rating-bar__button" @click="goBack">{{ t('memory.rate-back') }}</button>
      </div>
      <p v-if="capped" class="rating-bar__note">{{ t('memory.rate-capped') }}</p>
    </template>

    <p v-if="failure" class="rating-bar__error" role="alert">{{ failure }}</p>
  </section>
</template>

<style scoped>
/* Shown on the exam pages, which have neither the paper palette nor the shared
   button styles. It stays in view while the explanations scroll. */
.rating-bar {
  position: sticky;
  top: 0;
  z-index: 2;
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 8px 12px;
  margin-block-end: 0.9rem;
  padding: 0.6rem 0.75rem;
  border: 1px solid var(--unified-border, #8885);
  border-radius: 0.65rem;
  background: var(--anth-surface);
  color: inherit;
}

.rating-bar__question { margin: 0; font: inherit; font-weight: 650; }
.rating-bar__grades,
.rating-bar__next { display: flex; flex-wrap: wrap; gap: 6px; margin-inline-start: auto; }

.rating-bar__button {
  min-height: 36px;
  padding: 4px 14px;
  border: 1px solid var(--unified-border, #8887);
  border-radius: 999px;
  background: transparent;
  color: inherit;
  font: inherit;
  cursor: pointer;
}
.rating-bar__button:hover:not(:disabled) { border-color: currentColor; }
.rating-bar__button.is-primary { background: var(--anth-ink); color: var(--anth-surface); }
.rating-bar__button:focus-visible { outline: 2px solid currentColor; outline-offset: 2px; }
.rating-bar__button:disabled { opacity: 0.6; cursor: default; }

.rating-bar__status { display: flex; flex-wrap: wrap; align-items: center; gap: 8px; margin: 0; font-weight: 650; }
.rating-bar__note { flex-basis: 100%; margin: 0; font-size: 0.9em; opacity: 0.8; }
.rating-bar__error { margin: 0; color: var(--anth-danger); }
</style>
