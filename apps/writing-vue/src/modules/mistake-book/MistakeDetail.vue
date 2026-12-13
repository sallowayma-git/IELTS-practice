<template>
  <article class="mistake-detail" aria-labelledby="mistake-detail-heading" data-mistake-detail>
    <header class="mistake-detail__header">
      <div class="mistake-detail__titles">
        <p class="mistake-detail__kicker">{{ SUBJECTS[occurrence.activity] }} · {{ kindLabel(occurrence) }}</p>
        <h2 id="mistake-detail-heading" tabindex="-1">{{ occurrence.title || t('history.unknown-passage') }} · {{ questionLabel(occurrence, detail) }}</h2>
      </div>
      <button class="btn btn-secondary btn-sm mistake-detail__close" type="button" @click="$emit('close')">{{ t('history.close') }}</button>
    </header>

    <p v-if="listeningFill" class="section-meta">{{ t('history.answered-at-2') }} {{ formatMistakeTime(occurrence.completedAt) }}</p>
    <label v-else class="field mistake-detail__attempt">
      <span class="field-label">{{ t('history.wrong-answer-record') }}</span>
      <select class="select" :value="occurrenceKey(occurrence)" @change="$emit('attempt', $event.target.value)">
        <option v-for="item in attempts" :key="occurrenceKey(item)" :value="occurrenceKey(item)">
          {{ formatMistakeTime(item.completedAt) }} · {{ reasonLabel(item.reasonIds) }}
        </option>
      </select>
    </label>

    <div v-if="detailLoading" class="section-meta" role="status">{{ t('history.loading-the-original-question-and-explanation') }}</div>
    <div v-else-if="materialStatus" class="inline-message inline-message-warning" role="status">
      {{ materialStatus }}
      <button class="btn btn-secondary btn-sm" type="button" @click="$emit('retry')">{{ t('history.reload-original-question') }}</button>
    </div>
    <p v-if="detail?.versionUnverified" class="section-meta">{{ unverifiedVersionNotice() }}</p>

    <section v-if="detail?.instructions || detail?.stem || detail?.options?.length || detail?.images?.length" class="mistake-detail__section">
      <h3>{{ t('history.original-question') }}</h3>
      <p v-if="detail.instructions" class="mistake-detail__instructions">{{ detail.instructions }}</p>
      <div v-if="detail.stem || detail.images?.length || detail.options?.length" class="mistake-detail__well">
        <p v-if="detail.stem" class="mistake-detail__text" data-mistake-stem>{{ detail.stem }}</p>
        <img v-for="image in detail.images || []" :key="image.src" class="mistake-detail__image" :src="image.src" :alt="image.alt || t('history.original-question-image')" />
        <ul v-if="detail.options?.length" class="mistake-detail__options">
          <li v-for="(option, index) in detail.options" :key="index" class="mistake-detail__text">
            <strong v-if="option.label">{{ option.label }}. </strong>{{ option.text }}
          </li>
        </ul>
      </div>
    </section>

    <dl class="mistake-detail__answers">
      <div class="mistake-detail__tile mistake-detail__tile--wrong">
        <dt>{{ t('history.your-answer') }}</dt>
        <dd :class="{ 'is-empty': !givenAnswer }">{{ givenAnswer || t('reading.unanswered') }}</dd>
      </div>
      <div class="mistake-detail__tile mistake-detail__tile--right">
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

    <section v-if="listeningFill && !detailLoading" class="mistake-detail__section">
      <h3>{{ t('history.original-listening-sentence') }}</h3>
      <template v-if="detail?.listeningEvidence?.sentences.length">
        <p v-for="sentence in detail.listeningEvidence.sentences" :key="sentence.id" class="mistake-detail__text mistake-detail__quote" lang="en">{{ sentence.text }}</p>
      </template>
      <p v-else class="section-meta">{{ t('history.the-source-has-no-verified-location') }}</p>
    </section>

    <section v-if="detail?.explanation" class="mistake-detail__section">
      <h3>{{ t('history.source-explanation') }}</h3>
      <dl class="mistake-detail__notes">
        <template v-for="(line, index) in explanationLines" :key="index">
          <dt v-if="line.label">{{ line.label }}</dt>
          <dd :class="[line.label ? 'mistake-detail__note' : 'mistake-detail__note mistake-detail__note--bare', { 'mistake-detail__quote': line.quote }]" :lang="line.quote ? 'en' : undefined">{{ line.text }}</dd>
        </template>
      </dl>
    </section>
    <section v-if="detail?.passageNote" class="mistake-detail__section">
      <h3>{{ t('history.passage-note') }}</h3>
      <p class="mistake-detail__text">{{ detail.passageNote }}</p>
    </section>

    <form class="mistake-detail__review" aria-labelledby="mistake-review-heading" @submit.prevent="$emit('save')">
      <h3 id="mistake-review-heading">{{ t('history.my-review') }}</h3>
      <div class="mistake-detail__tags" role="group" :aria-label="t('history.primary-reason')">
        <span class="field-label">{{ t('history.primary-reason') }}</span>
        <button v-for="reason in reasons" :key="reason.id" type="button" :disabled="busy"
          :data-mistake-reason="reason.id" :aria-pressed="draft.reasonIds.includes(reason.id)"
          @click="$emit('reason', draft.reasonIds.includes(reason.id)
            ? draft.reasonIds.filter(id => id !== reason.id) : [...draft.reasonIds, reason.id])">
          {{ reason.label }}
        </button>
      </div>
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

defineEmits(['close', 'attempt', 'reason', 'note', 'save', 'copy', 'retry'])

const materialStatus = computed(() => mistakeMaterialStatus(props.detail))
const givenAnswer = computed(() => answerText(props.occurrence.answer).trim())

// "标签：内容" lines become label/content rows; anything else stays a bare paragraph.
const LABELLED = /^\s*([^\s：:]{1,12})[：:]\s*(.*)$/
const HAN = /[\u4e00-\u9fff]/
const mostlyLatin = text => {
  const chars = text.replace(/\s/g, '')
  return chars.length > 0 && (chars.match(/[A-Za-z]/g) || []).length / chars.length > 0.6
}
const explanationLines = computed(() => String(props.detail?.explanation || '').split(/\r?\n/)
  .map(line => line.trim()).filter(Boolean).map(line => {
    const match = LABELLED.exec(line)
    if (!match || !HAN.test(match[1])) return { label: '', text: line, quote: false }
    return { label: match[1], text: match[2], quote: match[1].includes('定位句') && mostlyLatin(match[2]) }
  }))

function reasonLabel(ids) {
  return props.reasons.filter(reason => ids.includes(reason.id)).map(reason => reason.label).join(' · ') || t('history.uncategorised')
}
</script>

<style scoped>
.mistake-detail { display: grid; gap: var(--anth-space-5); min-width: 0; padding: var(--anth-space-5) var(--anth-space-6) var(--anth-space-6); }
.mistake-detail h2, .mistake-detail h3, .mistake-detail p { margin: 0; }
.mistake-detail h2 { font-size: var(--anth-text-lg); }
.mistake-detail h3 { font-size: var(--anth-text-sm); color: var(--anth-ink-soft); letter-spacing: 0.04em; }
.mistake-detail__header { display: flex; align-items: flex-start; justify-content: space-between; gap: var(--anth-space-3); }
.mistake-detail__titles { display: grid; gap: var(--anth-space-1); min-width: 0; }
.mistake-detail__titles h2 { overflow-wrap: anywhere; }
.mistake-detail__kicker { font-size: var(--anth-text-xs); color: var(--anth-ink-muted); letter-spacing: 0.04em; }
.mistake-detail__close { flex: none; }
.mistake-detail__actions { display: flex; align-items: center; flex-wrap: wrap; gap: var(--anth-space-2); }
.mistake-detail__section { display: grid; gap: var(--anth-space-2); }
.mistake-detail__instructions { font-size: var(--anth-text-xs); color: var(--anth-ink-muted); white-space: pre-wrap; overflow-wrap: anywhere; }
.mistake-detail__well { display: grid; gap: var(--anth-space-2); padding: var(--anth-space-3) var(--anth-space-4); border-radius: var(--anth-radius-md); background: var(--anth-surface-sunken); }
.mistake-detail__options { margin: 0; padding-inline-start: var(--anth-space-5); }
.mistake-detail__text { white-space: pre-wrap; overflow-wrap: anywhere; }
.mistake-detail__image { max-width: 100%; height: auto; }
.mistake-detail__answers { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: var(--anth-space-3); margin: 0; }
.mistake-detail__tile { display: grid; gap: var(--anth-space-1); align-content: start; padding: var(--anth-space-3) var(--anth-space-4); border: 1px solid transparent; border-radius: var(--anth-radius-md); }
.mistake-detail__tile--wrong { background: var(--anth-danger-soft); border-color: var(--anth-danger-border); }
.mistake-detail__tile--right { background: var(--anth-success-soft); border-color: var(--anth-success-border); }
.mistake-detail__tile dt { font-size: var(--anth-text-xs); color: var(--anth-ink-muted); }
.mistake-detail__tile dd { margin: 0; overflow-wrap: anywhere; font-weight: var(--anth-weight-semibold); }
.mistake-detail__tile dd.is-empty { color: var(--anth-ink-muted); font-style: italic; font-weight: normal; }
.mistake-detail__accepted { list-style: none; padding: 0; margin: 0; }
.mistake-detail__notes { display: grid; grid-template-columns: max-content minmax(0, 1fr); gap: var(--anth-space-2) var(--anth-space-4); margin: 0; }
.mistake-detail__notes dt { font-size: var(--anth-text-sm); color: var(--anth-ink-muted); white-space: nowrap; }
.mistake-detail__note { margin: 0; white-space: pre-wrap; overflow-wrap: anywhere; }
.mistake-detail__note--bare { grid-column: 1 / -1; }
.mistake-detail__quote { padding: var(--anth-space-1) var(--anth-space-3); border-inline-start: 3px solid var(--anth-accent); background: var(--anth-accent-soft); border-radius: 0 var(--anth-radius-md) var(--anth-radius-md) 0; font-style: italic; }
.mistake-detail__review { display: grid; gap: var(--anth-space-3); padding: var(--anth-space-4); border: 1px solid var(--anth-rule); border-radius: var(--anth-radius-md); background: var(--anth-surface-sunken); }
.mistake-detail__tags { display: flex; flex-wrap: wrap; align-items: center; gap: 8px; }
.mistake-detail__tags button { border: 1px solid var(--anth-rule); background: var(--anth-surface-raised); border-radius: 999px; color: inherit; padding: 6px 12px; font: inherit; font-size: 13px; cursor: pointer; overflow-wrap: anywhere; }
.mistake-detail__tags button:hover, .mistake-detail__tags button[aria-pressed=true] { border-color: var(--anth-accent-ink); color: var(--anth-accent-ink); background: var(--anth-accent-soft); }
.mistake-detail__tags button[aria-pressed=true]::before { content: '✓ '; }
.mistake-detail__review textarea { width: 100%; resize: vertical; }
@media (max-width: 560px) {
  .mistake-detail { padding: var(--anth-space-4); }
  .mistake-detail__answers { grid-template-columns: minmax(0, 1fr); }
  .mistake-detail__notes { grid-template-columns: minmax(0, 1fr); gap: 0; }
  .mistake-detail__notes dt { margin-top: var(--anth-space-2); }
}
</style>
