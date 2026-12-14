<template>
  <div class="vocab-session">
    <section ref="panel" tabindex="-1" class="card vocab-session__lesson" aria-labelledby="vocab-session-title">
      <header class="vocab-session__header">
        <div class="vocab-session__heading">
          <h2 id="vocab-session-title">{{ title }}</h2>
          <span v-if="stage !== 'complete' && stage !== 'batch-finished'" class="section-meta">{{ t('vocabulary.batch') }} {{ session.batchNumber }} {{ t('vocabulary.completed') }} {{ progress.done }}/{{ progress.total }} {{ t('vocabulary.retesting') }} {{ progress.retesting }}</span>
        </div>
        <button v-if="showClose" class="btn btn-ghost btn-sm" type="button" :disabled="hasPendingSaves" @click="close">
          {{ t('vocabulary.close') }}
        </button>
      </header>

      <div v-if="!finished && progress.total" class="vocab-session__progress" role="progressbar" :aria-label="t('vocabulary.batch-review-progress')"
        aria-valuemin="0" :aria-valuemax="progress.total" :aria-valuenow="progress.done"
        :aria-valuetext="t('vocabulary.completed-retesting-total', { p0: (progress.done), p1: (progress.retesting), p2: (progress.total) })">
        <span class="vocab-session__progress-done" :style="{ flexGrow: progress.done }" />
        <span class="vocab-session__progress-retest" :style="{ flexGrow: progress.retesting }" />
        <span class="vocab-session__progress-rest" :style="{ flexGrow: progress.untouched }" />
      </div>

      <div v-if="roundTotal" class="vocab-session__chips" :aria-label="t('vocabulary.study-round-statistics')">
        <span class="tag tag-neutral">{{ t('vocabulary.this-round') }} {{ reviewedCount }}/{{ roundTotal }}</span>
        <span class="tag tag-neutral">{{ t('vocabulary.new') }} {{ session.freshTotal }}</span>
        <span class="tag tag-neutral">{{ t('vocabulary.review') }} {{ session.dueTotal }}</span>
        <span class="tag tag-neutral">{{ t('vocabulary.accuracy') }} {{ accuracy }}%</span>
      </div>

      <p v-if="saveError" class="inline-message inline-message-error vocab-session__save-error" role="alert">
        <span>{{ saveError }}</span>
        <button class="btn btn-secondary btn-sm" type="button" :disabled="saving" @click="drainSaves">{{ t('vocabulary.retry-save') }}</button>
      </p>

      <div class="vocab-session__content">
        <template v-if="stage === 'recall' && current">
          <div class="vocab-session__word">
            <div class="vocab-session__wordline">
              <p class="vocab-session__term heading-serif" lang="en">{{ current.term }}</p>
              <WordPronunciation :key="current.id" :term="current.term" />
            </div>
            <p v-if="phonetic(current) || current.partOfSpeech" class="vocab-session__meta">
              <span v-if="phonetic(current)"><span class="sr-only">{{ t('vocabulary.pronunciation') }}</span>/{{ phonetic(current) }}/</span>
              <span v-if="current.partOfSpeech">{{ current.partOfSpeech }}</span>
            </p>
            <button class="btn btn-ghost btn-sm vocab-session__reveal" type="button" aria-keyshortcuts="F"
              :aria-expanded="detailsOpen" aria-controls="vocab-word-details" @click="toggleMeaning">
              {{ detailsOpen ? t('vocabulary.hide-definition') : t('vocabulary.show-definition') }} <kbd>F</kbd>
            </button>
          </div>
          <div class="vocab-session__ratings" role="group" :aria-label="t('vocabulary.recall-rating')">
            <button v-for="rating in RATINGS" :key="rating.value" class="btn btn-secondary" type="button"
              :aria-keyshortcuts="bindings[rating.value]" @click="rate(rating.value)">
              {{ rating.label }} <kbd>{{ bindings[rating.value] }}</kbd>
            </button>
          </div>
        </template>

        <template v-else-if="stage === 'spelling' && current">
          <div class="vocab-session__prompt">
            <p class="vocab-session__definition">{{ meaning(current) || t('vocabulary.recall-the-word-you-just-saw') }}</p>
            <p v-if="spellingExample" class="vocab-session__example" lang="en">{{ spellingExample }}</p>
          </div>
          <form class="vocab-session__form" @submit.prevent="submit">
            <input ref="inputEl" v-model="typed" class="input vocab-session__input" type="text"
              autocomplete="off" autocapitalize="off" spellcheck="false" :aria-label="t('vocabulary.spell-the-word')" :placeholder="t('vocabulary.spell-this-word')" />
            <button class="btn btn-primary btn-lg" type="submit" :disabled="!typed.trim()">{{ t('vocabulary.confirm') }}</button>
          </form>
          <p v-if="spellingMisses > 0" class="inline-message inline-message-warning" role="status">
            {{ t('vocabulary.incorrect-spelling-try-again') }} {{ remainingTries }} {{ t('vocabulary.attempts-left') }}
          </p>
          <div class="vocab-session__footer">
            <template v-if="session.recognition !== 'wrong'">
              <span v-if="session.mistaken" class="section-meta" role="status">{{ t('vocabulary.mistaken-done') }}</span>
              <button v-else class="btn btn-ghost btn-sm vocab-session__mistaken" type="button" @click="markMistakenNow">{{ t('vocabulary.mistaken-button') }}</button>
            </template>
            <button class="btn btn-ghost" type="button" @click="skipCurrent">{{ t('vocabulary.skip-spelling') }}</button>
          </div>
        </template>

        <template v-else-if="stage === 'feedback'">
          <div class="vocab-session__feedback" aria-live="polite">
            <p class="section-meta">{{ feedbackLabel }}</p>
            <div class="vocab-session__wordline">
              <p class="vocab-session__term heading-serif" lang="en">{{ detailWord.term }}</p>
              <WordPronunciation :term="detailWord.term" />
            </div>
            <p v-if="phonetic(detailWord) || detailWord.partOfSpeech" class="vocab-session__meta">
              <span v-if="phonetic(detailWord)"><span class="sr-only">{{ t('vocabulary.pronunciation') }}</span>/{{ phonetic(detailWord) }}/</span>
              <span v-if="detailWord.partOfSpeech">{{ detailWord.partOfSpeech }}</span>
            </p>
            <p v-if="feedback.answer && !feedback.correct" class="vocab-session__meta">{{ t('vocabulary.your-spelling') }}{{ feedback.answer }}</p>
            <p v-if="feedback.result.first" class="vocab-session__verdict">{{ verdictLine(feedback.result, feedback.spellingMisses) }}</p>
            <template v-if="feedback.result.first">
              <p v-if="!feedback.saved" class="section-meta" role="status">{{ t('vocabulary.saving-review-progress') }}</p>
              <template v-else-if="feedback.saved.item.review">
                <p class="vocab-session__schedule">{{ scheduleLine(feedback.previous, feedback.saved.item.review, feedback.saved.scheduled) }}</p>
                <MemoryCurve v-if="feedback.saved.scheduled !== false" :review="feedback.saved.item.review" :previous="feedback.previous" />
              </template>
            </template>
            <p v-if="cycleFeedback" class="section-meta">{{ cycleFeedback }}</p>
            <p v-if="previousLine" class="section-meta">{{ previousLine }}</p>
            <button class="btn btn-ghost btn-sm vocab-session__reveal" type="button" aria-keyshortcuts="F"
              :aria-expanded="detailsOpen" aria-controls="vocab-word-details" @click="toggleMeaning">
              {{ detailsOpen ? t('vocabulary.hide-definition') : t('vocabulary.show-definition') }} <kbd>F</kbd>
            </button>
          </div>
          <button ref="nextEl" class="btn btn-primary vocab-session__next" type="button" @click="continueAfterFeedback">
            {{ session.stage === 'recall' ? t('vocabulary.next-word') : t('vocabulary.view-summary') }} <kbd>↵</kbd>
          </button>
        </template>

        <div v-else class="vocab-session__complete">
          <p class="vocab-session__complete-count">{{ stage === 'batch-finished' ? t('vocabulary.reviewed-in-this-batch', { p0: (session.batchCompleted) }) : t('vocabulary.reviewed-in-this-round', { p0: (reviewedCount) }) }} {{ t('vocabulary.words-4') }}</p>
          <div class="vocab-session__stats">
            <span class="tag tag-success">{{ t('vocabulary.correct-2') }} {{ summaryOutcomes.correct }}</span>
            <span class="tag tag-warning">{{ t('vocabulary.close-2') }} {{ summaryOutcomes.near }}</span>
            <span class="tag tag-danger">{{ t('vocabulary.incorrect-2') }} {{ summaryOutcomes.wrong }}</span>
          </div>
          <p v-if="hasPendingSaves && !saveError" class="section-meta" role="status">{{ t('vocabulary.saving-review-progress') }}</p>
          <p v-else-if="stage === 'batch-finished'" class="section-meta">{{ t('vocabulary.remaining') }} {{ session.backlog.length }} {{ t('vocabulary.words-to-practise') }}</p>
          <div class="vocab-session__summary-actions">
            <button v-if="stage === 'batch-finished'" class="btn btn-primary" type="button" @click="startNextBatch">{{ t('vocabulary.next-batch') }}</button>
            <button v-if="!finished" :class="['btn', stage === 'batch-finished' ? 'btn-secondary' : 'btn-primary']"
              type="button" :disabled="hasPendingSaves" @click="finish">
              {{ stage === 'batch-finished' ? t('vocabulary.end-round') : t('vocabulary.done') }}
            </button>
          </div>
        </div>
      </div>
    </section>
    <aside v-if="detailsVisible" id="vocab-word-details" class="card vocab-session__details" :aria-label="t('vocabulary.word-details')">
        <div id="vocab-recall-meaning">
          <h3>{{ t('vocabulary.definition') }}</h3>
          <p class="vocab-session__detail-text">{{ meaning(detailWord) || t('vocabulary.no-definition-available') }}</p>
        </div>
        <div v-if="detailWord.example">
          <h3>{{ t('vocabulary.example') }}</h3>
          <p class="vocab-session__detail-text vocab-session__detail-example" lang="en">{{ detailWord.example }}</p>
        </div>
        <div>
          <h3>{{ t('vocabulary.review-history') }}</h3>
          <p v-if="answerLogFailed" class="section-meta">{{ t('vocabulary.could-not-load-answer-history') }}</p>
          <p v-else-if="!answerLog.length" class="section-meta">{{ t('vocabulary.no-answers-recorded-yet') }}</p>
          <ol v-else class="vocab-session__answers">
            <li v-for="record in answerLog" :key="record.id">
              <span class="vocab-session__answer-time">{{ relativeTime(record.answeredAt) }}</span>
              {{ gradeLabel(record.recognition) }} → {{ gradeLabel(record.grade) }}
              <template v-if="spellingDetail(record)"> · {{ spellingDetail(record) }}</template>
              <span v-if="!record.cycleType" class="tag tag-neutral">{{ t('vocabulary.scheduled') }}</span>
            </li>
          </ol>
        </div>
        <div v-if="detailWord.spelling?.userInput || detailWord.spelling?.count">
          <h3>{{ t('vocabulary.listening-spelling-mistakes') }}</h3>
          <p v-if="detailWord.spelling.userInput">{{ t('vocabulary.last-spelling') }}<span lang="en">{{ detailWord.spelling.userInput }}</span></p>
          <p v-if="detailWord.spelling.count">{{ t('vocabulary.spelling-mistakes') }} {{ detailWord.spelling.count }} {{ t('vocabulary.times') }}<template v-if="detailWord.spelling.questionId"> {{ t('vocabulary.question') }} {{ detailWord.spelling.questionId }}</template></p>
        </div>
        <div>
          <h3>{{ t('vocabulary.source-and-tags') }}</h3>
          <p v-if="detailWord.spelling?.assetId">{{ detailWord.spelling.assetId }}</p>
          <p v-else-if="detailWord.restoredSource">{{ detailWord.restoredSource }}</p>
          <p v-else-if="detailWord.sourceAssetId || detailWord.sourceAttemptId">{{ t('vocabulary.practice-history') }}</p>
          <p v-else-if="detailWord.tags?.includes('ielts-core')">{{ t('vocabulary.built-in-core-ielts-list') }}</p>
          <p v-else>{{ t('vocabulary.my-vocabulary') }}</p>
          <span v-for="tag in detailWord.tags" :key="tag" class="tag tag-neutral">{{ tag }}</span>
        </div>
        <form class="vocab-session__notes" @submit.prevent="saveNote">
          <label for="vocab-word-note">{{ t('vocabulary.notes') }}</label>
          <textarea id="vocab-word-note" v-model="noteDraft" class="input" rows="3" :disabled="!notesReady" :placeholder="t('vocabulary.add-a-memory-aid')" />
          <button class="btn btn-secondary btn-sm" type="submit" :disabled="noteBusy || !notesReady">{{ t('vocabulary.save-note') }}</button>
          <span v-if="noteStatus" class="section-meta" role="status">{{ noteStatus }}</span>
        </form>
    </aside>
  </div>
</template>

<script setup>
import { t } from '../../../i18n/index.js'
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { listVocabAnswers, recordVocabAnswer } from '@/api/enrichment-repository.js'
import WordPronunciation from './WordPronunciation.vue'
import MemoryCurve from '../../memory/MemoryCurve.vue'
import { scheduleLine, verdictLine } from '../vocabFeedback.js'
import { gradeLabel, previousAnswerLine, relativeTime, spellingDetail } from '../vocabAnswerHistory.js'
import { readVocabNotes, saveVocabNote, vocabNoteFor } from '../vocabNotes.js'
import { DEFAULT_VOCAB_SHORTCUTS, normalizeVocabShortcuts } from '../vocabReviewShortcuts.js'
import {
  GRADE, MAX_INTRA_CYCLES, batchProgress, createSession, markMistaken, nextBatch, rateRecall, restoreSession,
  serializeSession, skip, submitSpelling
} from '../vocabSessionCore.js'

const props = defineProps({
  items: { type: Array, required: true },
  batchSize: { type: Number, default: undefined },
  newLimit: { type: Number, default: undefined },
  reviewLimit: { type: Number, default: undefined },
  showClose: { type: Boolean, default: true },
  active: { type: Boolean, default: true },
  listId: { type: String, default: null },
  preferNew: { type: Boolean, default: false },
  shortcuts: { type: Object, default: () => DEFAULT_VOCAB_SHORTCUTS },
  snapshot: { type: Object, default: null }
})
const emit = defineEmits(['close', 'updated', 'finished', 'snapshot'])

const RATINGS = [
  { value: 'easy', get label() { return t('vocabulary.easy') } },
  { value: 'good', get label() { return t('vocabulary.good') } },
  { value: 'hard', get label() { return t('vocabulary.hard') } },
  { value: 'wrong', get label() { return t('vocabulary.again') } }
]

const bindings = computed(() => normalizeVocabShortcuts(props.shortcuts) || DEFAULT_VOCAB_SHORTCUTS)
const restored = restoreSession(props.snapshot, props.items, { pauseBetweenBatches: true })
const resumed = restored ? props.snapshot : null
// Unsaved answers outlive the round. Replay them using the original requestId
// before another queue can be built from updated review state.
const pendingAnswers = ref(Array.isArray(props.snapshot?.pending) ? props.snapshot.pending : [])
const session = ref(restored ?? createSession(pendingAnswers.value.length ? [] : props.items, {
  batchSize: props.batchSize,
  newLimit: props.newLimit,
  reviewLimit: props.reviewLimit,
  preferNew: props.preferNew,
  sessionId: crypto.randomUUID(),
  pauseBetweenBatches: true
}))
const zeroOutcomes = () => ({ correct: 0, near: 0, wrong: 0 })
const typed = ref('')
const feedback = ref(null)
const detailsOpen = ref(false)
const notesReady = ref(false)
const notes = ref({})
const noteDraft = ref('')
const noteBusy = ref(false)
const noteStatus = ref('')
const answerLog = ref([])
const answerLogFailed = ref(false)
const saving = ref(false)
const saveError = ref('')
const finished = ref(false)
// True once the definition was opened while recalling; it caps the rating at "vague".
let peeked = false
const outcomes = ref({ ...zeroOutcomes(), ...resumed?.outcomes })
const batchOutcomes = ref({ ...zeroOutcomes(), ...resumed?.batchOutcomes })
const panel = ref(null)
const inputEl = ref(null)
const nextEl = ref(null)
let closed = false
let notesRead = 0
let answersRead = 0

const stage = computed(() => feedback.value ? 'feedback' : finished.value ? 'complete' : session.value.stage)
const displayedItems = computed(() => new Map(props.items.map(item => [item.id, item])))
const displayWord = word => word && (displayedItems.value.get(word.id) || word)
const current = computed(() => displayWord(session.value.current))
const stats = computed(() => session.value.stats)
const spellingMisses = computed(() => session.value.spellingMisses)
const remainingTries = computed(() => Math.max(0, 3 - spellingMisses.value))
const progress = computed(() => batchProgress(session.value))
const roundTotal = computed(() => session.value.dueTotal + session.value.freshTotal)
const reviewedCount = computed(() => Object.values(stats.value).reduce((total, count) => total + count, 0))
const accuracy = computed(() => {
  const roundView = stage.value === 'complete'
  const completed = roundView ? reviewedCount.value : session.value.batchCompleted
  const correct = (roundView ? outcomes.value : batchOutcomes.value).correct
  return completed ? Math.round(correct * 100 / completed) : 0
})
const summaryOutcomes = computed(() => stage.value === 'batch-finished' ? batchOutcomes.value : outcomes.value)
const detailWord = computed(() => displayWord(feedback.value?.word) || current.value)
const previousLine = computed(() => feedback.value ? previousAnswerLine(answerLog.value, feedback.value.requestId) : '')
const detailsVisible = computed(() => detailsOpen.value && detailWord.value)
const hasPendingSaves = computed(() => pendingAnswers.value.length > 0)
const queuedIds = computed(() => session.value.batch.concat(session.value.backlog).map(word => word.id))
defineExpose({ hasPendingSaves, queuedIds })
const title = computed(() => ({
  recall: t('vocabulary.recall-the-word'), spelling: t('vocabulary.spell-from-the-prompt'), feedback: t('vocabulary.word-feedback'),
  'batch-finished': t('vocabulary.batch-review-complete'), complete: t('vocabulary.review-round-complete')
})[stage.value])
const feedbackLabel = computed(() => {
  if (feedback.value.skipped) return t('vocabulary.spelling-skipped-needs-practice')
  if (!feedback.value.correct) return t('vocabulary.misspelled-needs-practice')
  if (feedback.value.outcome === 'near') return t('vocabulary.correct-practise-again')
  return feedback.value.result.grade === 'wrong' ? t('vocabulary.correct-spelling-needs-practice') : t('vocabulary.correct-spelling')
})
const cycleFeedback = computed(() => {
  const result = feedback.value?.result
  if (!result) return ''
  if (result.previousCycleType === 'easy_verification') {
    return result.needsReview ? t('vocabulary.familiar-word-verified-next-review-scheduled') : t('vocabulary.familiar-word-check-failed-returned-to-this')
  }
  if (result.cycleType === 'easy_verification') return t('vocabulary.a-familiar-word-check-is-scheduled-spell')
  if (result.cycleType === 'normal') return t('vocabulary.retesting-cycles-complete-practise-again-later', { p0: (result.intraCycles), p1: (MAX_INTRA_CYCLES) })
  return result.previousCycleType === 'normal' && result.intraCycles >= MAX_INTRA_CYCLES
    ? t('vocabulary.reached-the-retest-limit-this-word-is', { p0: (MAX_INTRA_CYCLES) }) : ''
})
const spellingExample = computed(() => {
  if (!current.value?.example) return ''
  const term = current.value.term.trim().replace(/[.*+?^${}()|[\]\\]/g, '\\$&')
  return current.value.example.replace(new RegExp(`\\b${term}\\b`, 'gi'), '＿＿＿')
})

watch([() => detailWord.value?.id, () => props.listId], syncNote, { immediate: true })
watch(() => detailsOpen.value && detailWord.value?.id, () => void loadAnswers(), { immediate: true })
watch(() => props.active, active => { if (active) void loadNotes() }, { immediate: true })

function syncNote() {
  noteDraft.value = vocabNoteFor(notes.value, props.listId, detailWord.value?.id)
  noteStatus.value = ''
}

async function loadNotes() {
  const request = ++notesRead
  notesReady.value = false
  try {
    const loaded = await readVocabNotes()
    if (closed || request !== notesRead) return
    const wordId = detailWord.value?.id
    const previous = vocabNoteFor(notes.value, props.listId, wordId)
    const latest = vocabNoteFor(loaded, props.listId, wordId)
    notes.value = loaded
    if (noteDraft.value === previous) syncNote()
    else if (latest !== previous) noteStatus.value = t('vocabulary.the-saved-note-changed-your-draft-is')
    notesReady.value = true
  } catch {
    if (!closed && request === notesRead) noteStatus.value = t('vocabulary.could-not-load-the-note')
  }
}

async function loadAnswers() {
  const request = ++answersRead
  const wordId = detailsOpen.value && detailWord.value?.id
  if (!wordId) return
  if (answerLog.value[0]?.itemId !== wordId) answerLog.value = []
  try {
    const records = await listVocabAnswers(wordId, 10)
    if (closed || request !== answersRead) return
    answerLog.value = records
    answerLogFailed.value = false
  } catch {
    if (closed || request !== answersRead) return
    answerLog.value = []
    answerLogFailed.value = true
  }
}

async function saveNote() {
  if (noteBusy.value || !notesReady.value || !detailWord.value) return
  const id = detailWord.value.id
  const scope = props.listId
  noteBusy.value = true
  noteStatus.value = ''
  try {
    notes.value = await saveVocabNote(scope, id, noteDraft.value)
    if (!closed && detailWord.value?.id === id && props.listId === scope) noteStatus.value = t('vocabulary.note-saved')
  } catch {
    if (!closed && detailWord.value?.id === id && props.listId === scope) noteStatus.value = t('vocabulary.could-not-save-the-note-try-again')
  } finally {
    noteBusy.value = false
  }
}

function phonetic(word) {
  return String(word.phonetic ?? '').trim().replace(/^[\s/]+|[\s/]+$/g, '')
}

function focusWhenActive(target) {
  nextTick(() => { if (props.active) target.value?.focus() })
}

function meaning(word) {
  const definition = word.definition?.trim()
  if (definition && definition !== '待补充释义') return definition
  return word.spelling ? t('vocabulary.no-chinese-definition-available') : ''
}

function toggleMeaning() {
  detailsOpen.value = !detailsOpen.value
  if (stage.value === 'recall' && detailsOpen.value) peeked = true
}

function rate(value) {
  if (stage.value !== 'recall' || !current.value) return
  detailsOpen.value = false
  session.value = rateRecall(session.value, value, { peeked })
  peeked = false
  focusWhenActive(inputEl)
}

function markMistakenNow() {
  if (stage.value !== 'spelling') return
  session.value = markMistaken(session.value)
  focusWhenActive(inputEl)
}

function showFeedback(next, answer, skipped = false) {
  const before = session.value
  session.value = next
  typed.value = ''
  const result = next.lastResult
  if (!result || result === before.lastResult) {
    focusWhenActive(inputEl)
    return
  }
  const correct = !skipped && answer.toLowerCase() === before.current.term.trim().toLowerCase()
  const misses = before.spellingMisses + Number(!skipped && !correct)
  // Round statistics follow the first answer, the one that schedules the word.
  const outcome = { wrong: 'wrong', hard: 'near' }[result.firstGrade] ?? 'correct'
  const requestId = crypto.randomUUID()
  feedback.value = {
    word: before.current, result, answer, skipped, correct, outcome, requestId,
    previous: before.current.review ?? null,
    spellingMisses: misses,
    saved: null
  }
  detailsOpen.value = true
  focusWhenActive(nextEl)
  queueAnswer(answerCommand(before, result, requestId, answer, misses, skipped), outcome)
  emitSnapshot()
  if (!saveError.value) void drainSaves()
}

function answerCommand(before, result, requestId, answer, spellingMisses, skipped) {
  return {
    requestId,
    answeredAt: new Date().toISOString(),
    itemId: result.id,
    listId: props.listId,
    sessionId: session.value.sessionId ?? null,
    recognition: GRADE[before.recognition],
    grade: GRADE[result.grade],
    spellingAnswer: answer || null,
    spellingMisses,
    skipped,
    cycleType: result.previousCycleType,
    intraCycles: result.intraCycles,
    final: result.needsReview,
    intraGrades: result.needsReview ? result.intraGrades : null
  }
}

function queueAnswer(command, outcome) {
  if (command.final) {
    outcomes.value[outcome]++
    batchOutcomes.value[outcome]++
  }
  pendingAnswers.value = [...pendingAnswers.value, command]
}

function emitSnapshot() {
  emit('snapshot', {
    ...serializeSession(session.value),
    outcomes: { ...outcomes.value },
    batchOutcomes: { ...batchOutcomes.value },
    pending: pendingAnswers.value.map(entry => ({ ...entry }))
  })
}

function submit() {
  const answer = typed.value.trim()
  if (stage.value !== 'spelling' || !answer) return
  showFeedback(submitSpelling(session.value, answer), answer)
}

function skipCurrent() {
  if (stage.value !== 'spelling') return
  showFeedback(skip(session.value), '', true)
}

function continueAfterFeedback() {
  feedback.value = null
  detailsOpen.value = false
  focusWhenActive(panel)
}

function startNextBatch() {
  session.value = nextBatch(session.value, props.batchSize)
  batchOutcomes.value = zeroOutcomes()
  emitSnapshot()
  focusWhenActive(panel)
}

async function drainSaves() {
  if (saving.value) return
  saving.value = true
  saveError.value = ''
  try {
    while (pendingAnswers.value.length) {
      const answer = pendingAnswers.value[0]
      const { item, scheduled } = await recordVocabAnswer(answer)
      if (!item) throw new Error('Missing saved vocabulary item')
      pendingAnswers.value = pendingAnswers.value.slice(1)
      emitSnapshot()
      if (closed) continue
      applySavedReview(answer, item, scheduled)
      if (detailsOpen.value && detailWord.value?.id === answer.itemId) void loadAnswers()
    }
  } catch (err) {
    if (!closed) {
      console.error(t('vocabulary.could-not-save-the-review'), err)
      saveError.value = t('vocabulary.could-not-save-the-review-try-again')
    }
  } finally {
    saving.value = false
  }
}

function applySavedReview(answer, item, scheduled) {
  if (feedback.value?.requestId === answer.requestId) feedback.value.saved = { item, scheduled }
  emit('updated', item)
}

function close() {
  if (hasPendingSaves.value) return
  closed = true
  emit('close')
}

function finish() {
  if (hasPendingSaves.value) return
  finished.value = true
  emit('finished')
  if (props.showClose) close()
}

function handleKeyboard(event) {
  const target = event.target instanceof Element ? event.target : null
  if (closed || !props.active || !panel.value?.getClientRects().length || document.querySelector('dialog[open]') ||
      event.defaultPrevented || event.repeat || event.isComposing || event.ctrlKey || event.altKey || event.metaKey) return
  if (event.key === 'Escape' && detailsVisible.value) {
    event.preventDefault()
    detailsOpen.value = false
    focusWhenActive(panel)
    return
  }
  if (target?.closest('input, textarea, select, [contenteditable]:not([contenteditable="false"])')) return
  if (stage.value === 'recall') {
    if (event.shiftKey && !/^[0-9]$/.test(event.key)) return
    const key = event.key.toUpperCase()
    const rating = RATINGS.find(entry => bindings.value[entry.value] === key)
    if (rating) {
      event.preventDefault()
      rate(rating.value)
    } else if (key === 'F' || event.code === 'KeyF') {
      event.preventDefault()
      toggleMeaning()
    }
  } else if (stage.value === 'feedback' && !event.shiftKey && (event.key.toUpperCase() === 'F' || event.code === 'KeyF')) {
    event.preventDefault()
    toggleMeaning()
  } else if (event.key === 'Enter' && !event.shiftKey && !target?.closest('button, a')) {
    if (stage.value === 'feedback') continueAfterFeedback()
    else if (stage.value === 'batch-finished') startNextBatch()
    else if (stage.value === 'complete' && !finished.value) finish()
    else return
    event.preventDefault()
  }
}

onMounted(() => {
  document.addEventListener('keydown', handleKeyboard)
  if (pendingAnswers.value.length) void drainSaves()
})
onBeforeUnmount(() => {
  closed = true
  document.removeEventListener('keydown', handleKeyboard)
})
</script>

<style scoped>
.vocab-session {
  display: grid;
  grid-template-columns: minmax(0, 1fr);
  align-items: start;
  gap: var(--anth-space-4);
}
.vocab-session__lesson,
.vocab-session__content {
  display: flex;
  flex-direction: column;
  gap: var(--anth-space-4);
  min-width: 0;
}
.vocab-session__lesson {
  width: min(100%, 52rem);
  justify-self: center;
  padding: var(--anth-space-6);
}
.vocab-session__details {
  display: grid;
  align-content: start;
  gap: var(--anth-space-4);
  padding: var(--anth-space-4);
  width: min(100%, 52rem);
  justify-self: center;
  overflow-wrap: anywhere;
}
.vocab-session__details h3,
.vocab-session__details p { margin: 0 0 var(--anth-space-1); }
.vocab-session__details h3 { font-size: var(--anth-text-body-size); }
.vocab-session__details .tag { margin-inline-end: .25rem; }
.vocab-session__answers { margin: 0; padding: 0; list-style: none; display: grid; gap: var(--anth-space-1); }
.vocab-session__answers li {
  font-size: var(--anth-text-body-lg-size);
  line-height: var(--anth-text-body-lg-line);
}
.vocab-session__answer-time { color: var(--anth-ink-muted); margin-inline-end: .25rem; }
.vocab-session__notes { display: grid; justify-items: start; gap: var(--anth-space-2); min-width: 0; }
.vocab-session__notes textarea { width: 100%; min-height: 5rem; resize: vertical; }
.vocab-session__verdict { margin: 0; color: var(--anth-ink-soft); }
.vocab-session__schedule { margin: 0; font-size: var(--anth-text-body-lg-size); font-weight: var(--anth-weight-semibold); }
.vocab-session__mistaken { color: var(--anth-ink-muted); }
.vocab-session__chips { display: flex; flex-wrap: wrap; gap: var(--anth-space-2); }
.vocab-session__progress {
  display: flex;
  width: 100%;
  height: 6px;
  overflow: hidden;
  border-radius: var(--anth-radius-chip);
}
.vocab-session__progress > span { flex-basis: 0; flex-shrink: 0; min-width: 0; }
.vocab-session__progress-done { background: var(--anth-accent); }
.vocab-session__progress-retest { background: var(--anth-accent); opacity: .4; }
.vocab-session__progress-rest { background: var(--anth-rule); }
.vocab-session__header,
.vocab-session__heading,
.vocab-session__wordline,
.vocab-session__meta,
.vocab-session__footer,
.vocab-session__summary-actions {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: var(--anth-space-2) var(--anth-space-3);
}
.vocab-session__header {
  justify-content: space-between;
  padding-bottom: var(--anth-space-3);
  border-bottom: 1px solid var(--anth-rule);
}
.vocab-session__heading h2,
.vocab-session__definition {
  margin: 0;
  font-size: var(--anth-text-h2-size);
  line-height: var(--anth-text-h2-line);
}
.vocab-session__word,
.vocab-session__prompt,
.vocab-session__feedback,
.vocab-session__complete {
  display: grid;
  justify-items: center;
  gap: var(--anth-space-3);
  padding-block: var(--anth-space-5);
  text-align: center;
}
.vocab-session__word { min-height: 12rem; align-content: center; }
.vocab-session__wordline,
.vocab-session__meta,
.vocab-session__footer,
.vocab-session__summary-actions { justify-content: center; }
.vocab-session__term {
  margin: 0;
  font-family: var(--anth-font-serif);
  font-size: clamp(32px, 5vw, 54px);
  font-weight: var(--anth-weight-semibold);
  line-height: 1.15;
  overflow-wrap: anywhere;
}
.vocab-session__meta,
.vocab-session__example,
.vocab-session__complete-count {
  margin: 0;
  color: var(--anth-ink-muted);
  overflow-wrap: anywhere;
}
.vocab-session__example,
.vocab-session__details .vocab-session__detail-text {
  font-size: var(--anth-text-body-lg-size);
  line-height: var(--anth-text-body-lg-line);
}
.vocab-session__example,
.vocab-session__details .vocab-session__detail-example {
  font-family: var(--anth-font-serif);
  font-style: italic;
}
.vocab-session__definition {
  font-family: var(--anth-font-serif);
  overflow-wrap: anywhere;
}
.vocab-session__ratings {
  display: grid;
  grid-template-columns: repeat(4, minmax(0, 1fr));
  gap: var(--anth-space-2);
}
.vocab-session__ratings .btn { width: 100%; }
.vocab-session kbd {
  display: inline-grid;
  min-width: 1.4em;
  padding-inline: .2em;
  place-items: center;
  border: 1px solid currentColor;
  border-radius: 4px;
  font-size: .78em;
  opacity: .76;
}
.vocab-session__form,
.vocab-session__save-error,
.vocab-session__stats {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: var(--anth-space-2);
}
.vocab-session__form .vocab-session__input {
  flex: 1 1 160px;
  min-height: 52px;
  padding-inline: var(--anth-space-4);
  font-family: var(--anth-font-serif);
  font-size: var(--anth-text-h2-size);
}
.vocab-session__save-error { justify-content: space-between; }
.vocab-session__stats { justify-content: center; }
.vocab-session__next { align-self: center; }
@media (min-width: 1060px) {
  .vocab-session { grid-template-columns: minmax(14rem, 1fr) minmax(0, 52rem) minmax(14rem, 1fr); }
  .vocab-session__lesson { grid-column: 2; }
  .vocab-session__details { grid-column: 3; width: min(100%, 20rem); justify-self: start; }
}
@media (max-width: 520px) {
  .vocab-session__lesson { padding: var(--anth-space-5) var(--anth-space-4); }
  .vocab-session__ratings { grid-template-columns: repeat(2, minmax(0, 1fr)); }
}
</style>
