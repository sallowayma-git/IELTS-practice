<template>
  <section class="online-suite-passage" :class="{ 'review-mode': reviewing }"
    @click="interactions.handleWorkspaceClick" @keydown="interactions.handleWorkspaceKeydown"
    @dragstart="interactions.handleDragStart" @dragend="interactions.handleDragEnd"
    @dragover="interactions.handleDragOver" @dragleave="interactions.handleDragLeave" @drop="interactions.handleDrop">
    <p class="sr-only" role="status">{{ interactions.dragInteractionStatus.value }}</p>
    <ReadingPassagePane :passage-blocks="passageBlocks"
      :material="review?.studyMaterial || null" :located-sentences="locatedSentences" aria-label="阅读原文" />
    <ReadingQuestionPane :payload="displayPayload" :get-group-official-explanations="explanationsForGroup"
      :get-group-range="groupRange" :normalize-question-id="normalizeQuestionId"
      :get-display-label="interactions.getDisplayLabel" :format-review-answer="formatAnswer"
      aria-label="阅读题目" @question-input="controls.handleQuestionInput" @locate-answer="locateAnswer">
      <section v-if="reviewing" class="online-suite-comparison" aria-label="逐题复盘">
        <h3>逐题复盘</h3>
        <table>
          <thead><tr><th scope="col">题号</th><th scope="col">你的答案</th><th scope="col">参考答案</th><th scope="col">结果</th></tr></thead>
          <tbody>
            <tr v-for="id in payload.questionOrder" :key="id">
              <th scope="row">{{ interactions.getDisplayLabel(id) }}</th>
              <td>{{ formatAnswer(answers.getRawAnswer(id)) || '未作答' }}</td>
              <td>{{ formatAnswer(correctAnswers[id]) || '—' }}</td>
              <td>{{ scoreLabel(comparison[id]?.isCorrect) }}</td>
            </tr>
          </tbody>
        </table>
      </section>
    </ReadingQuestionPane>
  </section>
</template>

<script setup>
import { computed, nextTick, onMounted, ref, watch } from 'vue'
import ReadingPassagePane from './ReadingPassagePane.vue'
import ReadingQuestionPane from './ReadingQuestionPane.vue'
import { useReadingAnswers } from '../useReadingAnswers'
import { useReadingInteractions } from '../useReadingInteractions'
import { normalizeQuestionId } from '../readingQuestionIds'
import { projectSuiteHtml, suiteDisplayQuestionCount } from '../suiteNumbering.js'
import { useNativeAnswerControls } from '@/modules/reading-unified/composables/useNativeAnswerControls.js'
import { applyResultsToQuestionArea } from '@/modules/reading-unified/reviewMarks.js'

const props = defineProps({
  payload: { type: Object, required: true },
  initialAnswers: { type: Object, default: () => ({}) },
  review: { type: Object, default: null },
  questionOffset: { type: Number, default: 0 },
  readOnly: Boolean
})
const emit = defineEmits(['edit'])
const reviewing = computed(() => Boolean(props.review))
const locatedSentences = ref([])
const displayMap = computed(() => {
  let offset = props.questionOffset
  return Object.fromEntries(props.payload.questionOrder.map(id => {
    const width = suiteDisplayQuestionCount(props.payload.questionDisplayMap?.[id])
    const first = offset + 1
    offset += width
    return [id, width === 1 ? String(first) : `${first}–${offset}`]
  }))
})
const project = (html, questionBody) => projectSuiteHtml(html, props.payload.questionDisplayMap, displayMap.value, questionBody)
const passageBlocks = computed(() => (props.payload.passage?.blocks || []).map(block => ({
  ...block, html: project(block.html || block.bodyHtml)
})))
const displayPayload = computed(() => ({
  ...props.payload,
  questionGroups: props.payload.questionGroups.map(group => ({
    ...group, leadHtml: project(group.leadHtml), bodyHtml: project(group.bodyHtml, true)
  })),
  studyMaterial: props.review?.studyMaterial || null
}))
const answers = useReadingAnswers({
  payloadSource: () => props.payload,
  readOnlySource: () => props.readOnly,
  onSyncNative: questionId => controls.syncNativeControl(questionId),
  onMutate: (_id, _value, { changed, options }) => {
    if (changed && options.track) emit('edit', answers.snapshotAnswers())
  }
})
const interactions = useReadingInteractions({
  payloadSource: () => props.payload,
  displayMapSource: () => displayMap.value,
  readOnlyModeSource: () => props.readOnly,
  getAnswerValue: answers.getAnswerValue,
  getRawAnswer: answers.getRawAnswer,
  assignAnswer: answers.assignAnswer
})
const controls = useNativeAnswerControls({
  payloadSource: () => props.payload,
  readOnlySource: () => props.readOnly,
  getInteraction: interactions.getInteraction,
  getRawAnswer: answers.getRawAnswer,
  getAnswerEntries: answers.getAnswerEntries,
  setAnswer: answers.setAnswer,
  isDragDropControl: interactions.isDragDropControl,
  syncDropzoneControl: interactions.syncDropzoneControl
})
const correctAnswers = computed(() => props.review?.answerKey || props.payload.answerKey || {})
const comparison = computed(() => Object.fromEntries((props.review?.rows || []).map(row => {
  const id = normalizeQuestionId(row.questionId)
  return [id, { ...row, correctAnswer: row.correctAnswer ?? correctAnswers.value[id] }]
})))

function hydrate() {
  answers.initializeAnswers()
  for (const [id, value] of Object.entries(props.initialAnswers)) answers.assignAnswer(id, value)
}

async function syncControls() {
  await nextTick()
  controls.syncDomAnswers()
  interactions.setReadOnlyDomControls(props.readOnly, controls.syncNativeControl)
  applyResultsToQuestionArea(reviewing.value ? comparison.value : null, props.payload.questionDisplayMap, controls.resolveNativeQuestionIds)
}

function explanationsForGroup(group) {
  if (!reviewing.value) return []
  const ids = new Set(group.questionIds || [])
  const labels = new Set([...ids].map(id => String(props.payload.questionDisplayMap?.[id] || id.replace(/^q/, ''))))
  const explanation = props.review?.reviewExplanations || props.payload.reviewExplanations
  return (explanation?.questionExplanations || []).map((section, index) => ({
    sectionTitle: section.sectionTitle || `解析 ${index + 1}`,
    text: '',
    items: (section.items || []).filter(item => item.questionId
      ? ids.has(normalizeQuestionId(item.questionId)) : labels.has(String(item.questionNumber)))
  })).filter(section => section.items.length)
}

function groupRange(group) {
  const labels = (group.questionIds || []).map(interactions.getDisplayLabel)
  return labels.length < 2 ? `Q${labels[0] || '—'}` : `Q${labels[0]}–${labels.at(-1)}`
}

function formatAnswer(value) {
  return Array.isArray(value) ? value.join(' / ') : String(value ?? '')
}

function scoreLabel(value) {
  if (value === true) return '正确'
  if (value === false) return '错误'
  return '—'
}

async function locateAnswer(questionId) {
  locatedSentences.value = props.review?.studyMaterial?.questions?.[questionId]?.sentenceIds || []
  if (!locatedSentences.value.length) return
  await nextTick()
  const sentence = [...document.querySelectorAll('#left [data-study-sentence]')]
    .find(node => locatedSentences.value.includes(node.dataset.studySentence))
  sentence?.scrollIntoView({ block: 'center' })
}

hydrate()
onMounted(syncControls)
watch(() => [props.readOnly, reviewing.value], syncControls, { flush: 'post' })
</script>

<style scoped>
.online-suite-passage {
  display: grid;
  grid-template-columns: minmax(0, 1fr) minmax(0, 1fr);
  min-height: 0;
}

.online-suite-passage :deep(.pane) { min-width: 0; overflow-y: auto; }
.online-suite-passage :deep(.question-panel) { border-inline-start: 1px solid var(--line, #d7d7d7); }
.online-suite-comparison { margin-top: 20px; }
.online-suite-comparison table { width: 100%; border-collapse: collapse; }
.online-suite-comparison :is(td, th) { padding: 6px; border-bottom: 1px solid var(--line, #d7d7d7); text-align: start; overflow-wrap: anywhere; }

@media (max-width: 760px) {
  .online-suite-passage { grid-template-columns: minmax(0, 1fr); }
  .online-suite-passage :deep(.pane) { max-height: 55vh; }
  .online-suite-passage :deep(.question-panel) { border-inline-start: 0; border-top: 1px solid var(--line, #d7d7d7); }
}
</style>
