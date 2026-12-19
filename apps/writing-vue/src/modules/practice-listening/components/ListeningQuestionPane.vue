<template>
  <fieldset
    id="question-groups"
    class="listening-question-pane"
    :disabled="questionOnly || locked"
    data-listening-question-groups
    @input="$emit('question-input', $event)"
    @change="$emit('question-input', $event)"
    @focusout="$emit('question-input', $event)"
    @keydown.enter="$emit('question-input', $event)"
    @compositionstart="$emit('question-input', $event)"
    @compositionend="$emit('question-input', $event)"
  >
    <article
      v-for="group in groups"
      :key="group.groupId"
      class="listening-group unified-group"
      :data-group-id="group.groupId"
      :data-question-group-id="group.groupId"
      :data-question-ids="(group.questionIds || []).join(',')"
      :data-group-kind="group.kind"
    >
      <header v-if="!hasQuestionRange(group)" class="listening-group__head">
        <p class="listening-group__range">{{ rangeLabel(group) }}</p>
        <p class="listening-group__kind">{{ kindLabel(group.kind) }}</p>
      </header>
      <div
        v-if="group.leadHtml"
        class="listening-group__lead"
        v-html="renderHtml(group.leadHtml)"
      ></div>
      <div class="listening-group__body group-body" v-html="renderHtml(group.bodyHtml)"></div>
    </article>
  </fieldset>
</template>

<script setup>
import { listeningKindLabel, sectionLabel } from '../listeningTags.js'
import { questionOnlyHtml } from '../listeningBlindReview.js'

const props = defineProps({
  groups: { type: Array, default: () => [] },
  displayMap: { type: Object, default: () => ({}) },
  questionOnly: Boolean,
  locked: Boolean
})

defineEmits(['question-input'])

function renderHtml(html) {
  return props.questionOnly ? questionOnlyHtml(html) : html
}

function displayLabel(questionId) {
  return String(props.displayMap?.[questionId] || String(questionId || '').replace(/^q/i, ''))
}

function hasQuestionRange(group) {
  return /\bQuestions?\s+\d/i.test(String(group.leadHtml || '').replace(/<[^>]*>/g, ' '))
}

function rangeLabel(group) {
  const ids = Array.isArray(group?.questionIds) ? group.questionIds : []
  if (!ids.length) return sectionLabel(group?.section)
  const labels = ids.map(displayLabel).filter(Boolean)
  if (labels.length <= 1) return `Question ${labels[0] || ''}`
  return `Questions ${labels[0]}–${labels[labels.length - 1]}`
}

function kindLabel(kind) {
  return listeningKindLabel(kind)
}
</script>

<style scoped>
.listening-question-pane { min-inline-size: 0; margin: 0; border: 0; padding: 0; }
</style>
