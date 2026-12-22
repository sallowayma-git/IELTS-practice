<template>
  <li class="question" :data-path="path">
    <div class="question__head">
      <h4>{{ name }}</h4>
      <ItemActions :name="name" :index="q" :count="group.questions.length"
        @move="editor.edit((paper) => moveItem(paper, `groups.${g}.questions`, q, $event))"
        @remove="editor.edit((paper) => removeQuestion(paper, g, q))" />
    </div>

    <label v-if="choosesParagraph" class="field">
      <span class="field-label">{{ t('authoring.which-paragraph') }}</span>
      <select class="select" :value="paragraph" @change="editor.edit((paper) => setHeadingParagraph(paper, question.id, Number($event.target.value)))">
        <option :value="-1">{{ t('authoring.not-chosen') }}</option>
        <option v-for="(item, index) in editor.paper.value.passage.paragraphs" :key="index" :value="index" :disabled="taken(item)">
          {{ item.label ? t('authoring.paragraph-letter', { letter: item.label }) : t('authoring.paragraph-n', { n: index + 1 }) }}
        </option>
      </select>
    </label>
    <MarkupField v-if="showPrompt" :path="`${path}.prompt`" :label="t('authoring.question-text')" />
    <p v-if="completion && !placed && !question.prompt" class="field-help">{{ t('authoring.no-blank-yet') }}</p>

    <div v-for="value in unknown" :key="value" class="inline-message inline-message-warning question__unknown" role="alert">
      <span>{{ t('authoring.answer-unknown', { value }) }}</span>
      <button class="btn btn-secondary btn-sm" type="button" @click="setAnswer(ticked)">{{ t('authoring.clear-answer') }}</button>
    </div>

    <template v-if="kind === 'own'">
      <label v-if="group.taskType === 'multiple_choice'" class="field question__count">
        <span class="field-label">{{ t('authoring.how-many') }}</span>
        <select class="select" :value="question.points" @change="setPoints(Number($event.target.value))">
          <option v-for="count in countChoices" :key="count" :value="count">{{ count }}</option>
        </select>
      </label>
      <div :data-path="`${path}.answer`">
        <OptionList :g="g" :q="q" :legend="t('authoring.options-tick')" />
      </div>
    </template>

    <div v-else-if="kind === 'judge'" class="field" :data-path="`${path}.answer`">
      <span class="field-label">{{ t('authoring.answer') }}</span>
      <div class="segmented question__judge" role="group" :aria-label="t('authoring.answer')">
        <button v-for="word in JUDGE_WORDS[group.taskType]" :key="word" type="button" class="segmented-item"
          :class="{ active: ticked[0] === word }" :aria-pressed="ticked[0] === word ? 'true' : 'false'"
          @click="setAnswer(ticked[0] === word ? [] : [word])">{{ word }}</button>
      </div>
    </div>

    <label v-else-if="kind === 'bank'" class="field" :data-path="`${path}.answer`">
      <span class="field-label">{{ t('authoring.answer') }}</span>
      <select class="select" :value="ticked[0] ?? ''" @change="setAnswer($event.target.value ? [$event.target.value] : [])">
        <option value="">{{ t('authoring.not-chosen') }}</option>
        <option v-for="option in group.options" :key="option.label" :value="option.label">{{ option.label }} {{ option.text }}</option>
      </select>
    </label>

    <fieldset v-else class="question__answers" :data-path="`${path}.answer`">
      <legend class="field-label">{{ t('authoring.accepted-answers') }}</legend>
      <div v-for="(value, index) in answers" :key="index" class="question__answer">
        <input class="input" type="text" :value="value" :aria-label="t('authoring.answer-n', { n: index + 1 })"
          @input="setText(index, $event.target.value)" />
        <button v-if="answers.length > 1" class="btn btn-danger-ghost btn-sm" type="button"
          @click="setAnswer(answers.filter((_, at) => at !== index))">{{ t('authoring.remove', { name: t('authoring.answer-n', { n: index + 1 }) }) }}</button>
      </div>
      <div>
        <button class="btn btn-ghost btn-sm" type="button" @click="setAnswer([...answers, ''])">{{ t('authoring.add-alternative') }}</button>
      </div>
    </fieldset>
  </li>
</template>

<script setup>
import { computed, inject } from 'vue'
import { t } from '@/i18n/index.js'
import ItemActions from './ItemActions.vue'
import MarkupField from './MarkupField.vue'
import OptionList from './OptionList.vue'
import {
  JUDGE_WORDS, answerKind, headingParagraph, isCompletion, moveItem, removeQuestion, setAt, setHeadingParagraph,
  tickedLabels, unknownAnswers
} from './paper.js'

const props = defineProps({
  g: { type: Number, required: true },
  q: { type: Number, required: true }
})

const editor = inject('examEditor')
const group = computed(() => editor.paper.value.groups[props.g])
const question = computed(() => group.value.questions[props.q])
const path = computed(() => `groups.${props.g}.questions.${props.q}`)
const name = computed(() => t('authoring.question-n', { n: editor.numbers.value.get(question.value.id).label }))
const kind = computed(() => {
  const base = answerKind(group.value.taskType)
  return base === 'text' && group.value.options.length ? 'bank' : base
})
// What an answer can name; null when answers are typed.
const choices = computed(() => {
  if (kind.value === 'judge') return JUDGE_WORDS[group.value.taskType].map((label) => ({ label }))
  if (kind.value === 'text') return null
  return kind.value === 'own' && question.value.options.length ? question.value.options : group.value.options
})
const ticked = computed(() => choices.value ? tickedLabels(choices.value, question.value.answer) : [])
const unknown = computed(() => choices.value ? unknownAnswers(choices.value, question.value.answer) : [])
const completion = computed(() => isCompletion(group.value.taskType))
const placed = computed(() => editor.blanks.value.has(question.value.id))
const choosesParagraph = computed(() => group.value.taskType === 'matching_headings' && !!editor.paper.value.passage)
const paragraph = computed(() => headingParagraph(editor.paper.value, question.value.id))
const showPrompt = computed(() => {
  // A question that already stands as a blank in the content needs no text of its own.
  if (question.value.prompt) return true
  return !choosesParagraph.value && !placed.value
})
const countChoices = computed(() => [...new Set([2, 3, 4, 5, question.value.points])].sort())
const answers = computed(() => question.value.answer.length ? question.value.answer : [''])

// A paragraph takes one heading.
const taken = (item) => editor.paper.value.groups.some((other) => other.taskType === 'matching_headings' &&
  other.questions.some((entry) => entry.id !== question.value.id && item.text.includes(`[[${entry.id}]]`)))

function setAnswer(answer, key) {
  editor.edit((paper) => setAt(paper, `${path.value}.answer`, answer), key)
}

function setText(index, value) {
  const next = answers.value.map((item, at) => at === index ? value : item)
  setAnswer(next.length === 1 && !next[0] ? [] : next, `${path.value}.answer.${index}`)
}

function setPoints(points) {
  editor.edit((paper) => setAt(paper, path.value, { ...question.value, points, answer: ticked.value.slice(0, points) }))
}
</script>

<style scoped>
.question { display: flex; flex-direction: column; gap: var(--anth-space-3); padding-top: var(--anth-space-4); border-top: 1px solid var(--anth-rule); }
.question__head { display: flex; align-items: center; justify-content: space-between; gap: var(--anth-space-3); }
.question__head h4 { margin: 0; }
.question__count { max-width: 200px; }
.question__unknown { display: flex; align-items: center; flex-wrap: wrap; gap: var(--anth-space-3); }
.question__judge { align-self: flex-start; }
.question__answers { display: flex; flex-direction: column; gap: var(--anth-space-2); min-width: 0; margin: 0; padding: 0; border: 0; }
.question__answer { display: flex; align-items: center; gap: var(--anth-space-2); }
</style>
