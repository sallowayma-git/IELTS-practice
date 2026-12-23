<template>
  <!-- Bottom practice nav: mirrors .practice-nav of the unified page. Single
       practice fills the section matching the asset category; the other two
       keep their placeholder totals and render as inactive strips. -->
  <div class="practice-nav" :class="{ 'suite-part-nav': partSummaries }" data-unified-practice-nav data-tour="reading-nav">
    <component
      :is="partSummaries ? 'div' : PassageSections"
      :ref="partSummaries ? 'sectionsEl' : undefined"
      :class="partSummaries ? 'part-nav-sections' : undefined"
    >
      <section
        v-for="part in partSections"
        :key="part.key"
        class="part-nav-section"
        :class="{ active: part.key === activePartKey, 'is-placeholder': part.placeholder }"
        :aria-label="`Part ${part.index} questions`"
      >
        <div
          class="part-nav-info"
          :class="{ 'is-linked': part.link }"
          :role="part.link ? 'button' : undefined"
          :tabindex="part.link ? 0 : undefined"
          @keydown.enter="part.link && $emit('open-part', part.link)"
          @keydown.space.prevent="part.link && $emit('open-part', part.link)"
          @click="part.link && $emit('open-part', part.link)"
        >
          <button
            v-if="sections"
            class="listening-section-nav__item"
            type="button"
            :disabled="part.total === 0"
            :aria-pressed="part.key === activePartKey ? 'true' : 'false'"
            :aria-label="t('reading.part-questions', { p0: (part.index), p1: (part.total) })"
            @click.stop="$emit('open-part', part.index)"
          >
            <span class="part-nav-name">Part {{ part.index }}</span>
            <span class="part-nav-status">{{ part.total }} {{ t('listening.questions') }}<span v-if="!part.placeholder"> {{ t('reading.answered') }} {{ part.answeredCount }}</span></span>
          </button>
          <template v-else>
            <div class="part-nav-name" :class="{ inactive: !part.placeholder && part.key !== activePartKey }">Part {{ part.index }}</div>
            <div class="part-nav-status">{{ part.answeredCount }} of {{ part.total }}</div>
          </template>
        </div>
        <div v-if="!part.placeholder || part.questions.length" class="part-nav-questions" :class="{ 'has-flag': part.questions.some(showFlag) }">
          <!-- Hover/focus on the column (number + its flag) mounts the flag, so
               moving from the number onto the flag never unmounts it. -->
          <div
            v-for="question in part.questions"
            :key="question.questionId"
            class="q-column"
            :class="{ 'has-flag': showFlag(question) }"
            :data-question-id="question.questionId"
            :data-part="part.key"
            @mouseenter="!part.placeholder && (hoverId = question.questionId)"
            @mouseleave="!part.placeholder && onMouseLeave(question.questionId)"
            @focusin="!part.placeholder && onFocusIn(question.questionId, $event)"
            @focusout="!part.placeholder && onFocusOut(question.questionId, $event)"
          >
            <div class="q-bar-segment" :class="question.status"></div>
            <button
              type="button"
              class="q-item"
              :disabled="part.placeholder && !part.link"
              :class="[question.status, { active: !part.placeholder && question.questionId === activeQuestionId, 'is-marked': question.marked }]"
              :title="t('listening.question-2', { p0: (question.label) })"
              @click="part.placeholder
                ? $emit('open-part', { ...part.link, questionId: question.questionId })
                : $emit('scroll-to-question', question.questionId)"
            >{{ question.label }}</button>
            <QuestionFlag
              v-if="showFlag(question)"
              :label="question.label"
              :marked="question.marked"
              :read-only="flagsReadOnly"
              @toggle="$emit('toggle-marked-question', question.questionId)"
            />
          </div>
        </div>
      </section>
    </component>
    <div class="nav-controls-right">
      <button
        v-if="showExit && !reviewMode"
        id="exit-btn"
        type="button"
        @click="$emit('leave')"
      >Exit</button>
      <button
        v-if="showReset"
        id="reset-btn"
        type="button"
        :title="resetLabel || undefined"
        :aria-label="resetLabel || undefined"
        :disabled="resetDisabled"
        @click="$emit('reset')"
      >Reset</button>
      <button
        v-if="reviewMode"
        id="exit-btn"
        class="practice-review-exit"
        type="button"
        @click="$emit('leave')"
      >Exit</button>
      <button
        v-else
        id="submit-btn"
        type="button"
        :title="submitLabel"
        :aria-label="submitLabel"
        :disabled="submitDisabled"
        :class="{ 'listening-practice__submit': Boolean(sections) }"
        @click="$emit('submit')"
      >
        <svg class="submit-btn-icon" viewBox="0 0 24 24" width="22" height="22" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><polyline points="20 6 9 17 4 12"/></svg>
      </button>
    </div>
  </div>
</template>

<script setup>
import { t } from '../../../i18n/index.js'
import { computed, onMounted, ref, watch } from 'vue'
import QuestionFlag from './QuestionFlag.vue'

const PassageSections = (_, { slots }) => slots.default()

const props = defineProps({
  questionOrder: { type: Array, default: () => [] },
  displayMap: { type: Object, default: () => ({}) },
  category: { type: String, default: 'P1' },
  hasAnswer: { type: Function, required: true },
  answerComparison: { type: Object, default: null },
  activeQuestionId: { type: String, default: '' },
  reviewMode: { type: Boolean, default: false },
  submitDisabled: { type: Boolean, default: false },
  submitLabel: { type: String, default: 'Submit' },
  resetDisabled: { type: Boolean, default: false },
  resetLabel: { type: String, default: '' },
  showExit: { type: Boolean, default: false },
  showReset: { type: Boolean, default: false },
  // Suite runs fill the other two parts from the suite sequence:
  // { p1: { answeredCount, total, displayMap, answerComparison, link }, ... }
  partSummaries: { type: Object, default: null },
  // Question flags: `isMarked(questionId)` is the page's normalizing lookup.
  // Read-only (review/replay) keeps marked flags visible but offers no toggle.
  sections: { type: Array, default: null },
  isMarked: { type: Function, default: () => false },
  flagsReadOnly: { type: Boolean, default: false }
})

defineEmits(['scroll-to-question', 'submit', 'reset', 'leave', 'open-part', 'toggle-marked-question'])

// A flag is mounted only for a marked question or one the pointer / keyboard
// focus is on; an idle nav therefore has exactly the pre-flag DOM.
const hoverId = ref('')
const focusId = ref('')

function showFlag(question) {
  if (question.otherPart) return false
  if (question.marked) return true
  if (props.flagsReadOnly) return false
  return hoverId.value === question.questionId || focusId.value === question.questionId
}

function onMouseLeave(questionId) {
  if (hoverId.value === questionId) hoverId.value = ''
}

// Only keyboard focus (focus-visible) counts: clicking a number must not leave
// its flag showing after the pointer moves away.
function onFocusIn(questionId, event) {
  let visible = true
  try { visible = event.target.matches(':focus-visible') } catch { /* old engines: treat as visible */ }
  if (visible) focusId.value = questionId
}

function onFocusOut(questionId, event) {
  if (event.currentTarget.contains(event.relatedTarget)) return
  if (focusId.value === questionId) focusId.value = ''
}

const PART_KEYS = ['p1', 'p2', 'p3']
const PART_TOTALS = { p1: 13, p2: 13, p3: 14 }

function partKeyFromCategory(category) {
  const normalized = String(category || '').toUpperCase()
  if (normalized === 'P2') return 'p2'
  if (normalized === 'P3') return 'p3'
  if (normalized === 'P4') return 'p4'
  return 'p1'
}

function comparisonStatus(comparison, questionId, answered) {
  const entry = comparison?.[questionId]
  if (!entry) return answered ? 'answered' : ''
  if (entry.isCorrect === true) return 'correct'
  if (entry.isCorrect === false) {
    const partial = Number(entry.partialCorrectCount) || 0
    const weight = Number(entry.weight) || 1
    return partial > 0 && weight > 1 ? 'partial' : 'incorrect'
  }
  return 'unknown'
}

const activePartKey = computed(() => partKeyFromCategory(props.category))
const sectionsEl = ref(null)

function revealActivePart() {
  if (!props.partSummaries) return
  const section = sectionsEl.value?.querySelector('.part-nav-section.active')
  if (!section) return
  const scrollArea = sectionsEl.value
  const left = section.offsetLeft
  const right = left + section.offsetWidth
  if (left < scrollArea.scrollLeft) scrollArea.scrollLeft = left
  else if (right > scrollArea.scrollLeft + scrollArea.clientWidth) {
    scrollArea.scrollLeft = Math.min(left, right - scrollArea.clientWidth)
  }
}

onMounted(revealActivePart)
watch([activePartKey, () => Boolean(props.partSummaries)], revealActivePart, { flush: 'post' })

const partSections = computed(() => (
  (props.sections ? props.sections.map((part) => `p${part.section}`) : PART_KEYS).map((key, sectionIndex) => {
    const section = props.sections?.[sectionIndex]
    const index = section?.section ?? sectionIndex + 1
    const placeholder = key !== activePartKey.value
    if (placeholder) {
      const summary = props.partSummaries?.[key] || null
      return {
        key,
        index,
        placeholder: true,
        answeredCount: summary?.answeredCount ?? 0,
        total: summary?.total ?? section?.questionIds.length ?? PART_TOTALS[key],
        link: summary?.link || null,
        questions: Object.entries(summary?.displayMap || {})
          .sort(([, a], [, b]) => Number.parseInt(a, 10) - Number.parseInt(b, 10))
          .map(([questionId, label]) => ({
            questionId,
            label,
            otherPart: true,
            status: props.reviewMode ? comparisonStatus(summary?.answerComparison, questionId, false) : ''
          }))
      }
    }
    const questions = props.questionOrder.map((questionId) => {
      const answered = Boolean(props.hasAnswer(questionId))
      return {
        questionId,
        label: props.displayMap[questionId] || String(questionId).replace(/^q/i, ''),
        status: props.reviewMode
          ? comparisonStatus(props.answerComparison, questionId, answered)
          : (answered ? 'answered' : ''),
        marked: Boolean(props.isMarked(questionId))
      }
    })
    return {
      key,
      index,
      placeholder: false,
      answeredCount: questions.filter((question) => props.hasAnswer(question.questionId)).reduce((count, question) => {
        const range = String(question.label).match(/^(\d+)\s*[-–]\s*(\d+)$/)
        return count + (props.partSummaries && range ? Number(range[2]) - Number(range[1]) + 1 : 1)
      }, 0),
      total: props.partSummaries?.[key]?.total ?? questions.length,
      link: null,
      questions
    }
  })
))
</script>

<style scoped>
.suite-part-nav .part-nav-sections { position: relative; display: flex; flex: 1 1 auto; min-width: 0; overflow-x: auto; }
.runified .suite-part-nav .part-nav-section { flex: 1 0 auto; min-width: max-content; gap: 6px; padding: 4px 5px; }
.runified .suite-part-nav .part-nav-section:not(.active) .part-nav-info { position: static; flex-direction: column; align-items: flex-start; gap: 0; padding: 0; }
.runified .suite-part-nav .part-nav-section:not(.active) .part-nav-status { display: block; }
.runified .suite-part-nav .part-nav-section:not(.active) .part-nav-questions { display: flex; }
.suite-part-nav .part-nav-info.is-linked { cursor: pointer; }
.suite-part-nav .q-item:disabled { color: var(--muted-ink); cursor: default; border-color: transparent; background: transparent; }
</style>
