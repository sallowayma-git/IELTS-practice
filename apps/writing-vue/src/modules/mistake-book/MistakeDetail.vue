<template>
  <article class="card mistake-detail" aria-labelledby="mistake-detail-heading" data-mistake-detail>
    <div class="mistake-detail__header">
      <div>
        <p class="section-meta">{{ SUBJECTS[occurrence.activity] }} · {{ kindLabel(occurrence) }}</p>
        <h2 id="mistake-detail-heading" tabindex="-1">{{ occurrence.title || t('history.unknown-passage') }} · {{ questionLabel(occurrence, detail) }}</h2>
      </div>
      <button class="btn btn-secondary btn-sm mistake-detail__back" type="button" @click="$emit('back')">{{ t('history.back-to-list') }}</button>
    </div>

    <p v-if="listeningFill" class="section-meta">{{ t('history.answered-at-2') }} {{ formatMistakeTime(occurrence.completedAt) }}</p>
    <label v-else class="field mistake-detail__attempt">
      <span class="field-label">{{ t('history.wrong-answer-record') }}</span>
      <select class="select" :value="occurrenceKey(occurrence)" @change="$emit('attempt', $event.target.value)">
        <option v-for="item in attempts" :key="occurrenceKey(item)" :value="occurrenceKey(item)">
          {{ formatMistakeTime(item.completedAt) }} · {{ reasonLabel(item.reasonId) }}
        </option>
      </select>
    </label>

    <div v-if="detailLoading" class="section-meta" role="status">{{ t('history.loading-the-original-question-and-explanation') }}</div>
    <div v-else-if="materialStatus" class="inline-message inline-message-warning" role="status">
      {{ materialStatus }}
      <button class="btn btn-secondary btn-sm" type="button" @click="$emit('retry')">{{ t('history.reload-original-question') }}</button>
    </div>
    <p v-if="detail?.versionUnverified" class="section-meta">{{ unverifiedVersionNotice() }}</p>
    <section v-if="detail?.instructions || detail?.stem || detail?.options?.length || detail?.images?.length" class="mistake-detail__question">
      <h3>{{ t('history.original-question') }}</h3>
      <p v-if="detail.instructions" class="mistake-detail__text">{{ detail.instructions }}</p>
      <p v-if="detail.stem" class="mistake-detail__text" data-mistake-stem>{{ detail.stem }}</p>
      <img v-for="image in detail.images || []" :key="image.src" class="mistake-detail__image" :src="image.src" :alt="image.alt || t('history.original-question-image')" />
      <ul v-if="detail.options?.length">
        <li v-for="(option, index) in detail.options" :key="index" class="mistake-detail__text">
          <strong v-if="option.label">{{ option.label }}. </strong>{{ option.text }}
        </li>
      </ul>
    </section>

    <dl class="mistake-detail__answers">
      <div><dt>{{ t('history.your-answer') }}</dt><dd>{{ answerText(occurrence.answer).trim() || t('reading.unanswered') }}</dd></div>
      <div>
        <dt>{{ t('reading.correct-answer') }}</dt>
        <dd>
          <ul v-if="listeningFill && detail?.listeningEvidence?.answers.length" class="mistake-detail__accepted">
            <li v-for="item in detail.listeningEvidence.answers" :key="item.answer">
              <span lang="en">{{ item.answer }}</span>
              <span v-if="item.phonetic" class="section-meta" lang="en"> {{ item.phonetic }}</span>
            </li>
          </ul>
          <template v-else>{{ answerText(detail?.correctAnswer).trim() || (detailLoading ? t('reading.loading-3') : t('history.not-provided-by-the-source')) }}</template>
        </dd>
      </div>
    </dl>

    <section v-if="listeningFill && !detailLoading" class="mistake-detail__context">
      <h3>{{ t('history.original-listening-sentence') }}</h3>
      <template v-if="detail?.listeningEvidence?.sentences.length">
        <p v-for="sentence in detail.listeningEvidence.sentences" :key="sentence.id" class="mistake-detail__text" lang="en">{{ sentence.text }}</p>
      </template>
      <p v-else class="section-meta">{{ t('history.the-source-has-no-verified-location') }}</p>
    </section>

    <section v-if="detail?.explanation" class="mistake-detail__context">
      <h3>{{ t('history.source-explanation') }}</h3>
      <p class="mistake-detail__text">{{ detail.explanation }}</p>
    </section>
    <section v-if="detail?.passageNote" class="mistake-detail__context">
      <h3>{{ t('history.passage-note') }}</h3>
      <p class="mistake-detail__text">{{ detail.passageNote }}</p>
    </section>

    <form class="mistake-detail__editor" @submit.prevent="$emit('save')">
      <label class="field">
        <span class="field-label">{{ t('history.primary-reason') }}</span>
        <select class="select" :value="draft.reasonId || ''" :disabled="busy" data-mistake-reason @change="$emit('reason', $event.target.value || null)">
          <option value="">{{ t('history.uncategorised') }}</option>
          <option v-for="reason in reasons" :key="reason.id" :value="reason.id">{{ reason.label }}</option>
        </select>
      </label>
      <label class="field">
        <span class="field-label">{{ t('history.note-for-this-mistake') }}</span>
        <textarea class="input" rows="4" :value="draft.note" :disabled="busy" data-mistake-note @input="$emit('note', $event.target.value)" />
      </label>
      <div class="mistake-detail__actions">
        <button class="btn btn-primary btn-sm" type="submit" :disabled="!dirty || busy">{{ t('history.save') }}</button>
        <button v-if="draft.note" class="btn btn-ghost btn-sm" type="button" :disabled="busy" @click="$emit('note', '')">{{ t('history.clear-note') }}</button>
      </div>
    </form>

    <div class="mistake-detail__actions">
      <RouterLink v-if="reviewTo" class="btn btn-secondary btn-sm" :to="reviewTo">{{ t('history.open-this-attempt-s-review') }}</RouterLink>
      <button class="btn btn-secondary btn-sm" type="button" :disabled="copying" @click="$emit('copy')">{{ t('history.copy-question') }}</button>
    </div>
  </article>
</template>

<script setup>
import { computed } from 'vue'
import { t } from '../../i18n/index.js'
import { SUBJECTS, unverifiedVersionNotice, answerText, formatMistakeTime, kindLabel, mistakeMaterialStatus, occurrenceKey, questionLabel } from './mistakeBook.js'

const props = defineProps({
  occurrence: { type: Object, required: true },
  attempts: { type: Array, required: true },
  reasons: { type: Array, required: true },
  draft: { type: Object, required: true },
  detail: { type: Object, default: null },
  reviewTo: { type: [Object, String], default: null },
  dirty: Boolean,
  busy: Boolean,
  copying: Boolean,
  detailLoading: Boolean,
  listeningFill: Boolean
})

defineEmits(['back', 'attempt', 'reason', 'note', 'save', 'copy', 'retry'])

const materialStatus = computed(() => mistakeMaterialStatus(props.detail))

function reasonLabel(id) {
  return props.reasons.find(reason => reason.id === id)?.label || t('history.uncategorised')
}
</script>

<style scoped>
.mistake-detail { display: grid; gap: var(--anth-space-4); min-width: 0; }
.mistake-detail h2, .mistake-detail h3, .mistake-detail p { margin: 0; }
.mistake-detail h2 { font-size: var(--anth-text-lg); }
.mistake-detail h3 { font-size: var(--anth-text-base); }
.mistake-detail__header, .mistake-detail__actions { display: flex; align-items: start; justify-content: space-between; flex-wrap: wrap; gap: var(--anth-space-2); }
.mistake-detail__header > div { min-width: 0; }
.mistake-detail__actions { justify-content: flex-start; }
.mistake-detail__question, .mistake-detail__context, .mistake-detail__editor { display: grid; gap: var(--anth-space-2); }
.mistake-detail__question ul { margin: 0; padding-inline-start: var(--anth-space-5); }
.mistake-detail__text { white-space: pre-wrap; overflow-wrap: anywhere; }
.mistake-detail__image { max-width: 100%; height: auto; }
.mistake-detail__answers { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: var(--anth-space-3); margin: 0; }
.mistake-detail__answers div { border: 1px solid var(--anth-rule); border-radius: var(--anth-radius-md); padding: var(--anth-space-3); }
.mistake-detail__answers dt { font-size: var(--anth-text-sm); color: var(--anth-ink-muted); }
.mistake-detail__answers dd { margin: 0; overflow-wrap: anywhere; }
.mistake-detail__accepted { list-style: none; padding: 0; margin: 0; }
.mistake-detail__editor textarea { width: 100%; resize: vertical; }
.mistake-detail__back { display: none; }
@media (max-width: 900px) { .mistake-detail__back { display: inline-flex; } }
</style>
