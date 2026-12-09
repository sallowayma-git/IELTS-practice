<template>
  <div class="vocab-session">
    <section ref="panel" tabindex="-1" class="card vocab-session__lesson" aria-labelledby="vocab-session-title">
      <header class="vocab-session__header">
        <div class="vocab-session__heading">
          <h2 id="vocab-session-title">{{ title }}</h2>
          <span v-if="stage !== 'complete' && stage !== 'batch-finished'" class="section-meta">第 {{ session.batchNumber }} 批 · 已完成 {{ progress.done }}/{{ progress.total }} · 重测中 {{ progress.retesting }}</span>
        </div>
        <button v-if="showClose" class="btn btn-ghost btn-sm" type="button" :disabled="hasPendingSaves" @click="close">
          关闭
        </button>
      </header>

      <div v-if="!finished && progress.total" class="vocab-session__progress" role="progressbar" aria-label="本批复习进度"
        aria-valuemin="0" :aria-valuemax="progress.total" :aria-valuenow="progress.done"
        :aria-valuetext="`已完成 ${progress.done}，重测中 ${progress.retesting}，共 ${progress.total}`">
        <span class="vocab-session__progress-done" :style="{ flexGrow: progress.done }" />
        <span class="vocab-session__progress-retest" :style="{ flexGrow: progress.retesting }" />
        <span class="vocab-session__progress-rest" :style="{ flexGrow: progress.untouched }" />
      </div>

      <div v-if="roundTotal" class="vocab-session__chips" aria-label="本轮学习统计">
        <span class="tag tag-neutral">本轮 {{ reviewedCount }}/{{ roundTotal }}</span>
        <span class="tag tag-neutral">新词 {{ session.freshTotal }}</span>
        <span class="tag tag-neutral">复习 {{ session.dueTotal }}</span>
        <span class="tag tag-neutral">正确率 {{ accuracy }}%</span>
      </div>

      <p v-if="saveError" class="inline-message inline-message-error vocab-session__save-error" role="alert">
        <span>{{ saveError }}</span>
        <button class="btn btn-secondary btn-sm" type="button" :disabled="saving" @click="drainSaves">重试保存</button>
      </p>

      <div class="vocab-session__content">
        <template v-if="stage === 'recall' && current">
          <div class="vocab-session__word">
            <div class="vocab-session__wordline">
              <p class="vocab-session__term heading-serif" lang="en">{{ current.term }}</p>
              <WordPronunciation :key="current.id" :term="current.term" />
            </div>
            <p v-if="phonetic(current) || current.partOfSpeech" class="vocab-session__meta">
              <span v-if="phonetic(current)"><span class="sr-only">音标</span>/{{ phonetic(current) }}/</span>
              <span v-if="current.partOfSpeech">{{ current.partOfSpeech }}</span>
            </p>
            <button class="btn btn-ghost btn-sm vocab-session__reveal" type="button" aria-keyshortcuts="F"
              :aria-expanded="detailsOpen" aria-controls="vocab-word-details" @click="toggleMeaning">
              {{ detailsOpen ? '隐藏释义' : '看释义' }} <kbd>F</kbd>
            </button>
          </div>
          <div class="vocab-session__ratings" role="group" aria-label="回忆评分">
            <button v-for="rating in RATINGS" :key="rating.value" class="btn btn-secondary" type="button"
              :aria-keyshortcuts="bindings[rating.value]" @click="rate(rating.value)">
              {{ rating.label }} <kbd>{{ bindings[rating.value] }}</kbd>
            </button>
          </div>
        </template>

        <template v-else-if="stage === 'spelling' && current">
          <div class="vocab-session__prompt">
            <p class="vocab-session__definition">{{ meaning(current) || '回想刚才看到的单词' }}</p>
            <p v-if="spellingExample" class="vocab-session__example" lang="en">{{ spellingExample }}</p>
          </div>
          <form class="vocab-session__form" @submit.prevent="submit">
            <input ref="inputEl" v-model="typed" class="input vocab-session__input" type="text"
              autocomplete="off" autocapitalize="off" spellcheck="false" aria-label="拼写单词" placeholder="拼写这个单词" />
            <button class="btn btn-primary btn-lg" type="submit" :disabled="!typed.trim()">确认</button>
          </form>
          <p v-if="spellingMisses > 0" class="inline-message inline-message-warning" role="status">
            拼写不对，再试一次（还剩 {{ remainingTries }} 次）
          </p>
          <div class="vocab-session__footer">
            <button class="btn btn-ghost" type="button" @click="skipCurrent">跳过拼写</button>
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
              <span v-if="phonetic(detailWord)"><span class="sr-only">音标</span>/{{ phonetic(detailWord) }}/</span>
              <span v-if="detailWord.partOfSpeech">{{ detailWord.partOfSpeech }}</span>
            </p>
            <p class="vocab-session__meta">回忆评分 · {{ feedback.recognition }}</p>
            <p v-if="feedback.answer" class="vocab-session__meta">你的拼写：{{ feedback.answer }}</p>
            <p v-if="feedback.spellingMisses" class="vocab-session__meta">拼写错误 {{ feedback.spellingMisses }} 次</p>
            <button class="btn btn-ghost btn-sm vocab-session__reveal" type="button" aria-keyshortcuts="F"
              :aria-expanded="detailsOpen" aria-controls="vocab-word-details" @click="toggleMeaning">
              {{ detailsOpen ? '隐藏释义' : '看释义' }} <kbd>F</kbd>
            </button>
            <p v-if="cycleFeedback" class="section-meta">{{ cycleFeedback }}</p>
            <p v-if="previousLine" class="section-meta">{{ previousLine }}</p>
            <p v-if="feedback.dueAt" class="section-meta">下次复习 · {{ feedback.dueAt }}</p>
            <p v-else-if="feedback.recorded" class="section-meta">复习结果已保存。</p>
            <dl v-if="feedback.review" class="vocab-session__review-metrics">
              <div><dt>间隔</dt><dd>{{ feedback.review.intervalDays }} 天</dd></div>
              <div><dt>难度因子</dt><dd>{{ Number(feedback.review.ease).toFixed(2) }}</dd></div>
              <div><dt>连续正确</dt><dd>{{ feedback.review.repetitions }} 次</dd></div>
            </dl>
            <dl v-else-if="feedback.result.provisionalEase !== null" class="vocab-session__review-metrics">
              <div><dt>本轮难度因子</dt><dd>{{ feedback.result.provisionalEase.toFixed(2) }}</dd></div>
            </dl>
          </div>
          <button ref="nextEl" class="btn btn-primary vocab-session__next" type="button" @click="continueAfterFeedback">
            {{ session.stage === 'recall' ? '下一词' : '查看小结' }} <kbd>↵</kbd>
          </button>
        </template>

        <div v-else class="vocab-session__complete">
          <p class="vocab-session__complete-count">{{ stage === 'batch-finished' ? `本批已复习 ${session.batchCompleted}` : `本轮已复习 ${reviewedCount}` }} 个单词</p>
          <div class="vocab-session__stats">
            <span class="tag tag-success">正确 {{ summaryOutcomes.correct }}</span>
            <span class="tag tag-warning">近似 {{ summaryOutcomes.near }}</span>
            <span class="tag tag-danger">错误 {{ summaryOutcomes.wrong }}</span>
          </div>
          <p v-if="hasPendingSaves && !saveError" class="section-meta" role="status">正在保存复习进度…</p>
          <p v-else-if="stage === 'batch-finished'" class="section-meta">还有 {{ session.backlog.length }} 个单词待练习</p>
          <div class="vocab-session__summary-actions">
            <button v-if="stage === 'batch-finished'" class="btn btn-primary" type="button" @click="startNextBatch">下一批</button>
            <button v-if="!finished" :class="['btn', stage === 'batch-finished' ? 'btn-secondary' : 'btn-primary']"
              type="button" :disabled="hasPendingSaves" @click="finish">
              {{ stage === 'batch-finished' ? '结束本轮' : '完成' }}
            </button>
          </div>
        </div>
      </div>
    </section>
    <aside v-if="detailsVisible" id="vocab-word-details" class="card vocab-session__details" aria-label="词汇详情">
        <div id="vocab-recall-meaning">
          <h3>释义</h3>
          <p class="vocab-session__detail-text">{{ meaning(detailWord) || '暂无释义' }}</p>
        </div>
        <div v-if="detailWord.example">
          <h3>例句</h3>
          <p class="vocab-session__detail-text vocab-session__detail-example" lang="en">{{ detailWord.example }}</p>
        </div>
        <div>
          <h3>复习记录</h3>
          <p v-if="answerLogFailed" class="section-meta">暂时无法读取作答记录</p>
          <p v-else-if="!answerLog.length" class="section-meta">还没有作答记录</p>
          <ol v-else class="vocab-session__answers">
            <li v-for="record in answerLog" :key="record.id">
              <span class="vocab-session__answer-time">{{ relativeTime(record.answeredAt) }}</span>
              {{ gradeLabel(record.recognition) }} → {{ gradeLabel(record.grade) }}
              <template v-if="spellingDetail(record)"> · {{ spellingDetail(record) }}</template>
              <span v-if="record.final" class="tag tag-neutral">已排期</span>
            </li>
          </ol>
        </div>
        <div v-if="detailWord.spelling?.userInput || detailWord.spelling?.count">
          <h3>听力错拼</h3>
          <p v-if="detailWord.spelling.userInput">最近拼写：<span lang="en">{{ detailWord.spelling.userInput }}</span></p>
          <p v-if="detailWord.spelling.count">错拼 {{ detailWord.spelling.count }} 次<template v-if="detailWord.spelling.questionId"> · 题目 {{ detailWord.spelling.questionId }}</template></p>
        </div>
        <div>
          <h3>来源与标签</h3>
          <p v-if="detailWord.spelling?.assetId">{{ detailWord.spelling.assetId }}</p>
          <p v-else-if="detailWord.restoredSource">{{ detailWord.restoredSource }}</p>
          <p v-else-if="detailWord.sourceAssetId || detailWord.sourceAttemptId">练习记录</p>
          <p v-else-if="detailWord.tags?.includes('ielts-core')">内置 IELTS 核心词表</p>
          <p v-else>我的词库</p>
          <span v-for="tag in detailWord.tags" :key="tag" class="tag tag-neutral">{{ tag }}</span>
        </div>
        <form class="vocab-session__notes" @submit.prevent="saveNote">
          <label for="vocab-word-note">笔记</label>
          <textarea id="vocab-word-note" v-model="noteDraft" class="input" rows="3" :disabled="!notesReady" placeholder="记录你的记忆技巧" />
          <button class="btn btn-secondary btn-sm" type="submit" :disabled="noteBusy || !notesReady">保存笔记</button>
          <span v-if="noteStatus" class="section-meta" role="status">{{ noteStatus }}</span>
        </form>
    </aside>
  </div>
</template>

<script setup>
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { listVocabAnswers, recordVocabAnswer } from '@/api/enrichment-repository.js'
import WordPronunciation from './WordPronunciation.vue'
import { gradeLabel, previousAnswerLine, relativeTime, spellingDetail } from '../vocabAnswerHistory.js'
import { readVocabNotes, saveVocabNote, vocabNoteFor } from '../vocabNotes.js'
import { DEFAULT_VOCAB_SHORTCUTS, normalizeVocabShortcuts } from '../vocabReviewShortcuts.js'
import {
  GRADE, MAX_INTRA_CYCLES, batchProgress, createSession, nextBatch, rateRecall, restoreSession,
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
  { value: 'easy', label: '很熟' },
  { value: 'good', label: '认识' },
  { value: 'hard', label: '模糊' },
  { value: 'wrong', label: '不认识' }
]

const bindings = computed(() => normalizeVocabShortcuts(props.shortcuts) || DEFAULT_VOCAB_SHORTCUTS)
const restored = restoreSession(props.snapshot, props.items, { pauseBetweenBatches: true })
const resumed = restored ? props.snapshot : null
const session = ref(restored ?? createSession(props.items, {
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
// Unsaved answers outlive the session itself: flush them even when the
// snapshot has no batch left to resume (the backend is idempotent per requestId).
const pendingAnswers = ref(Array.isArray(props.snapshot?.pending) ? props.snapshot.pending : [])
const answerLog = ref([])
const answerLogFailed = ref(false)
const saving = ref(false)
const saveError = ref('')
const finished = ref(false)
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
  recall: '回忆单词', spelling: '根据提示拼写', feedback: '本词反馈',
  'batch-finished': '本批复习完成', complete: '本轮复习结束'
})[stage.value])
const feedbackLabel = computed(() => {
  if (feedback.value.skipped) return '已跳过拼写 · 需要加强'
  if (!feedback.value.correct) return '拼写有误 · 需要加强'
  if (feedback.value.outcome === 'near') return '已拼对 · 建议再练'
  return feedback.value.result.grade === 'wrong' ? '拼写正确 · 需要加强' : '拼写正确'
})
const cycleFeedback = computed(() => {
  const result = feedback.value?.result
  if (!result) return ''
  if (result.previousCycleType === 'easy_verification') {
    return result.needsReview ? '熟词验证通过，进入下次复习。' : '熟词验证未通过，重新进入轮内学习。'
  }
  if (result.cycleType === 'easy_verification') return '已安排熟词验证，稍后再拼一次。'
  if (result.cycleType === 'normal') return `本轮重测 · 已循环 ${result.intraCycles}/${MAX_INTRA_CYCLES} 次，稍后再练。`
  return result.previousCycleType === 'normal' && result.intraCycles >= MAX_INTRA_CYCLES
    ? `已达到 ${MAX_INTRA_CYCLES} 次轮内重测上限，结束本词的轮内学习。` : ''
})
const spellingExample = computed(() => {
  if (!current.value?.example) return ''
  const term = current.value.term.trim().replace(/[.*+?^${}()|[\]\\]/g, '\\$&')
  return current.value.example.replace(new RegExp(`\\b${term}\\b`, 'gi'), '＿＿＿')
})

watch([() => detailWord.value?.id, () => props.listId], syncNote, { immediate: true })
watch([() => detailsOpen.value && detailWord.value?.id, () => props.listId], () => void loadAnswers(), { immediate: true })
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
    else if (latest !== previous) noteStatus.value = '词库中的笔记已更新。当前仍显示你的草稿。'
    notesReady.value = true
  } catch {
    if (!closed && request === notesRead) noteStatus.value = '暂时无法读取笔记。'
  }
}

async function loadAnswers() {
  const request = ++answersRead
  const wordId = detailsOpen.value && detailWord.value?.id
  if (!wordId) return
  if (answerLog.value[0]?.itemId !== wordId) answerLog.value = []
  try {
    const records = await listVocabAnswers(wordId, props.listId, 10)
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
    if (!closed && detailWord.value?.id === id && props.listId === scope) noteStatus.value = '笔记已保存。'
  } catch {
    if (!closed && detailWord.value?.id === id && props.listId === scope) noteStatus.value = '笔记保存失败，请重试。'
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
  return word.spelling ? '暂无中文释义' : ''
}

function toggleMeaning() {
  detailsOpen.value = !detailsOpen.value
}

function rate(value) {
  if (stage.value !== 'recall' || !current.value) return
  detailsOpen.value = false
  session.value = rateRecall(session.value, value)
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
  const outcome = result.grade === 'wrong' ? 'wrong' : (result.grade === 'hard' || misses ? 'near' : 'correct')
  const requestId = crypto.randomUUID()
  feedback.value = {
    word: before.current, result, answer, skipped, correct, outcome, requestId,
    recognition: RATINGS.find(rating => rating.value === before.recognition)?.label,
    spellingMisses: misses,
    dueAt: '', recorded: false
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
    cycleType: result.cycleType,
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
      const { item } = await recordVocabAnswer(answer)
      if (answer.final && !item) throw new Error('Missing saved vocabulary item')
      pendingAnswers.value = pendingAnswers.value.slice(1)
      emitSnapshot()
      if (closed) continue
      if (item) applySavedReview(answer, item)
      if (detailsOpen.value && detailWord.value?.id === answer.itemId) void loadAnswers()
    }
  } catch (err) {
    if (!closed) {
      console.error('保存复习记录失败:', err)
      saveError.value = '复习记录保存失败，请重试。'
    }
  } finally {
    saving.value = false
  }
}

function applySavedReview(answer, item) {
  if (feedback.value?.requestId === answer.requestId) {
    const date = new Date(item.review?.dueAt ?? '')
    feedback.value.dueAt = Number.isFinite(date.getTime()) ? date.toLocaleString() : ''
    feedback.value.recorded = true
    feedback.value.review = item.review
  }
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
.vocab-session__review-metrics { display: flex; gap: var(--anth-space-4); flex-wrap: wrap; margin: 0; }
.vocab-session__review-metrics dt { color: var(--anth-ink-muted); }
.vocab-session__review-metrics dd { margin: 0; }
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
