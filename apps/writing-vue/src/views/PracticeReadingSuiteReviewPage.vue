<template>
  <section ref="workspace" class="suite-review" data-suite-review-workspace>
    <header v-if="!readingPageProps" class="suite-review-fallback-header">
      <h1 class="suite-review-title">{{ t('history.review-full-set-2') }}</h1>
      <HistoryExitLink><template #history>{{ t('history.practice-records') }}</template>{{ t('history.practice-records') }}</HistoryExitLink>
    </header>
    <p v-if="error" class="suite-review-notice is-error" role="alert">{{ error }} <button class="btn-text" type="button" @click="load">{{ t('history.retry') }}</button></p>
    <p v-if="loading" class="suite-review-notice" role="status">{{ t('reading.loading-answers-for-the-full-set') }}</p>
    <template v-if="suite && !loading">
      <p v-if="suite.status==='completed' && passages.some(p=>!p.detail)" class="suite-review-notice" role="status">{{ t('reading.some-attempts-are-missing-the-available') }}</p>
      <component :is="readingPageProps ? PracticeReadingPage : 'div'" v-bind="readingPageProps || {}"
        :key="current?.entry.attemptId"
        :class="readingPageProps ? undefined : 'suite-review-fallback'"
        @suite-review-part="selectPart" @suite-review-ready="pageReady" @suite-reset="restart">
        <template #review-title><h1 class="suite-review-title">{{ t('history.review-full-set-2') }}</h1></template>
        <template #review-controls>
          <HistoryExitLink class="suite-review-history"><template #history>{{ t('history.practice-records') }}</template>{{ t('history.practice-records') }}</HistoryExitLink>
        </template>
        <div class="suite-review-details">
          <details class="suite-review-analysis" :open="analysisOpen" @toggle="analysisOpen = $event.currentTarget.open">
            <summary>{{ t('reading.suite-ai-review-title') }}</summary>
            <p v-if="suite.status!=='completed'">{{ t('reading.suite-ai-review-pending') }}</p>
            <p v-if="aiBusy" class="suite-review-notice" role="status">{{ t('reading.suite-ai-review-generating') }}</p>
            <p v-if="aiError" class="suite-review-notice is-error" role="alert">{{ aiError }} <button class="btn-text" type="button" :disabled="aiBusy" @click="runAi">{{ t('reading.suite-ai-review-retry') }}</button></p>
            <p v-if="!aiEnabled">{{ t('reading.suite-ai-coach-disabled') }}</p>
            <p v-for="message in aiMessages" :key="message.id" class="suite-ai-content">{{ message.content }}</p>
            <div v-if="aiMessages.length" class="suite-ai-references"><span>{{ t('reading.evidence') }}</span><button v-for="q in wrongQuestions" :key="q.key" class="btn-text" @click="jump(q)">{{ q.category }} · {{ q.label }}</button></div>
          </details>
          <details class="suite-review-comparison" :open="comparisonOpen" @toggle="comparisonOpen = $event.currentTarget.open">
            <summary>{{ t('reading.attempts-on-this-set') }}{{ comparisons.length }} {{ t('reading.attempts') }}</summary>
            <p>{{ t('reading.repeating-a-set-can-improve-familiarity') }}</p>
            <table v-if="comparisons.length"><thead><tr><th>{{ t('reading.completed-at') }}</th><th>{{ t('listening.full-set') }}</th><th>{{ t('listening.time-spent') }}</th><th>P1</th><th>P2</th><th>P3</th></tr></thead><tbody><tr v-for="row in comparisons" :key="row.suiteId"><td><router-link :to="{name:'PracticeReadingSuiteReview',params:{sessionId:row.suiteId}}">{{ row.completedAt?.slice(0,16).replace('T',' ') }}</router-link></td><td>{{ row.aggregate.correct }}/{{ row.aggregate.totalQuestions }} · {{ row.aggregate.percentage }}%</td><td>{{ duration(row.aggregate.duration) }}</td><td v-for="p in row.passages" :key="p.assetId">{{ p.scoreInfo?.correct }}/{{ p.scoreInfo?.totalQuestions }} · {{ duration(p.scoreInfo?.duration) }}</td></tr></tbody></table>
          </details>
          <span v-if="restarting || restartError" :role="restartError ? 'alert' : 'status'">{{ restartError || t('reading.creating-practice') }}</span>
        </div>
        <section v-if="!readingPageProps && current" class="suite-review-unavailable">
          <h2>{{ current.entry.category }} · {{ current.entry.title }}</h2>
          <p>{{ current.resourceMessage || t('reading.this-passage-s-answers-are-missing') }}</p>
          <table v-if="current.detail"><thead><tr><th>{{ t('reading.question-number') }}</th><th>{{ t('reading.saved-answers') }}</th><th>{{ t('reading.result') }}</th></tr></thead><tbody><tr v-for="a in current.detail.attempt.answers" :key="a.questionId" :data-review-question-id="a.questionId"><td>{{ current.displayMap[a.questionId] || a.questionId }}</td><td>{{ Array.isArray(a.answer)?a.answer.join(', '):a.answer || t('reading.unanswered') }}</td><td>{{ a.isCorrect?t('reading.correct'):t('reading.incorrect') }}</td></tr></tbody></table>
          <nav v-if="otherReviewParts.length" :aria-label="t('reading.other-attempts')">
            <button v-for="entry in otherReviewParts" :key="entry.index" class="btn-text" @click="selectPart(entry.index)">{{ t('reading.review-2') }} {{ entry.category }}</button>
          </nav>
        </section>
        <footer v-if="!readingPageProps" class="suite-review-fallback-footer">
          <button id="reset-btn" class="btn-text" type="button" :aria-label="t('reading.redo-this-set')" :disabled="resetDisabled" @click="restart">Reset</button>
        </footer>
      </component>
    </template>
  </section>
</template>
<script setup>
import { t } from '../i18n/index.js'
import {computed,nextTick,onMounted,onBeforeUnmount,ref,shallowRef,watch} from 'vue'
import {useRoute,useRouter} from 'vue-router'
import {suiteWorkflow} from '@/api/commands.js'
import {mapHistoryDetailToSubmission} from '@/api/history-repository.js'
import {readingCoachSettingsApi} from '@/modules/practice-reading/api'
import { normalizeQuestionId, resolveAnswerAliases } from '@/modules/practice-reading/readingQuestionIds'
import HistoryExitLink from '@/modules/history/components/HistoryExitLink.vue'
import PracticeReadingPage from './PracticeReadingPage.vue'
const props=defineProps({sessionId:{type:String,required:true}})
const route=useRoute(),router=useRouter(),data=ref(null),loading=ref(true),error=ref('')
const comparisons=ref([]),aiMessages=ref([]),aiBusy=ref(false),aiError=ref(''),aiEnabled=ref(true)
const analysisOpen=ref(false),comparisonOpen=ref(false)
const restarting=ref(false),restartError=ref('')
let generation=0,alive=true,redoKey=''
const suite=computed(()=>data.value?.suite),passages=computed(()=>data.value?.passages || [])
const displayMaps=computed(()=>passages.value.map(p=>p.displayMap))
const answerComparisons=computed(()=>passages.value.map(p=>mapHistoryDetailToSubmission(p.detail)?.answerComparison))
const part = computed(() => {
  const index = Number(route.query.part)
  return Number.isInteger(index) ? Math.max(0, Math.min(passages.value.length - 1, index)) : 0
})
const current=computed(()=>passages.value[part.value])
const otherReviewParts=computed(()=>passages.value.flatMap((p,index)=>p.detail && index!==part.value ? [{index,category:p.entry.category}] : []))
const resetDisabled=computed(()=>restarting.value || suite.value?.status!=='completed')
const readingPageProps=computed(()=>{
  const entry = current.value
  if (loading.value || !entry?.detail || !entry.resourceAvailable) return null
  return {
    assetId: entry.entry.assetId,
    sessionId: entry.entry.attemptId,
    suiteSessionId: props.sessionId,
    embeddedSuiteReview: true,
    reviewDisplayMaps: displayMaps.value,
    reviewAnswerComparisons: answerComparisons.value,
    suiteReviewDuration: suite.value.status === 'completed' ? suite.value.aggregate.duration : null,
    suiteResetDisabled: resetDisabled.value
  }
})
const allQuestions=computed(()=>passages.value.flatMap((p,i)=>(p.detail?.attempt.answers || []).map(a=>({key:`${i}:${a.questionId}`,part:i,category:p.entry.category,label:p.displayMap[a.questionId] || a.questionId,answer:a}))).sort((a,b)=>parseInt(a.label)-parseInt(b.label)))
const wrongQuestions=computed(()=>allQuestions.value.filter(q=>q.answer.isCorrect===false))
const duration=value=>{const n=Math.max(0,Math.floor(Number(value)||0));return t('reading.m-s', { p0: (Math.floor(n/60)), p1: (n%60) })}
const workspace = ref(null)
const readyPage = shallowRef(null)
const positions = new Map()
const repeatQuestion = ref(0)
let navigation = 0
const questionId = computed(() => {
  const value = route.query.question
  return normalizeQuestionId(Array.isArray(value) ? value[0] : value)
})

function selectPart(index = part.value, question) {
  if (!Number.isInteger(index) || !passages.value[index]) return
  const id = normalizeQuestionId(question)
  // Vue Router suppresses identical destinations. A second click should still
  // centre the question if the learner has since scrolled away.
  if (id && part.value === index && questionId.value === id) repeatQuestion.value++
  return router.replace({
    query: { ...route.query, part: String(index), suiteSessionId: props.sessionId, question: id || undefined }
  })
}

function jump(question) {
  return selectPart(question.part, question.answer.questionId)
}

function pageReady(page) {
  if (!alive || loading.value || page.attemptId !== current.value?.entry.attemptId) return
  readyPage.value = page
}

// The fallback table renders with the parent. The full reader reports readiness
// after its asset, answer controls and highlights have all been restored.
const navigationTarget = computed(() => {
  if (loading.value || !current.value) return null
  const { entry, detail, resourceAvailable } = current.value
  const embedded = detail && resourceAvailable
  const page = embedded ? readyPage.value : null
  if (embedded && (!page || page.attemptId !== entry.attemptId)) return null
  return { part: part.value, question: questionId.value, page }
})

function rememberPosition(root, index) {
  positions.set(index, {
    passage: root.querySelector('#left')?.scrollTop || 0,
    questions: root.querySelector('#right')?.scrollTop || 0,
    fallback: root.querySelector('.suite-review-unavailable')?.scrollTop || 0
  })
}

function restorePosition(root, position) {
  if (!position) return
  root.querySelector('#left')?.scrollTo(0, position.passage || 0)
  root.querySelector('#right')?.scrollTo(0, position.questions || 0)
  root.querySelector('.suite-review-unavailable')?.scrollTo(0, position.fallback || 0)
}

function findQuestion(root, id) {
  const aliases = resolveAnswerAliases(id)
  const candidates = root.querySelectorAll(
    '#left :is([data-question-id],[id$="-anchor"]), ' +
    '#right :is([data-review-question-id],[data-question-id],[data-question],[name],[id$="-anchor"]), ' +
    '.suite-review-unavailable [data-review-question-id]'
  )
  for (const node of candidates) {
    const keys = [node.dataset.reviewQuestionId, node.dataset.questionId, node.dataset.question, node.getAttribute('name')]
    if (keys.some(key => aliases.includes(key)) || aliases.some(alias => node.id === alias + '-anchor')) return node
  }
  return [...root.querySelectorAll('#right [data-question-ids]')].find(group =>
    group.dataset.questionIds.split(',').map(normalizeQuestionId).includes(id)
  )
}

async function positionReview([target], [previous]) {
  const token = ++navigation
  if (previous && previous.part !== part.value && !loading.value && workspace.value) {
    rememberPosition(workspace.value, previous.part)
    if (previous.page === readyPage.value) readyPage.value = null
  }
  if (!target) return
  await nextTick()
  const root = workspace.value
  if (!alive || token !== navigation || navigationTarget.value !== target || !root) return
  const question = target.question && findQuestion(root, target.question)
  if (question) {
    target.page?.focus(target.question)
    question.scrollIntoView({ block: 'center', behavior: 'instant' })
    return
  }
  restorePosition(root, positions.get(target.part) || target.page?.position)
}

watch([navigationTarget, repeatQuestion], positionReview)
function showAi(result){aiMessages.value=(result.messages||[]).filter(m=>m.role==='assistant'&&m.status==='completed')}
async function runAi() {
  if (aiBusy.value || !aiEnabled.value || suite.value?.status!=='completed') return
  aiBusy.value=true
  aiError.value=''
  const id=props.sessionId
  try {
    const result=await suiteWorkflow.runAiReview(id)
    if (!alive || id!==props.sessionId) return
    showAi(result)
    if (!aiMessages.value.length) throw new Error(t('reading.suite-ai-diagnosis-incomplete'))
  } catch (e) {
    if (alive && id===props.sessionId) aiError.value=e.message || t('reading.suite-ai-unavailable')
  } finally {
    if (id===props.sessionId) aiBusy.value=false
  }
}
async function load() {
  const g=++generation
  const id=props.sessionId
  loading.value=true
  error.value=''
  restartError.value=''
  analysisOpen.value=false
  comparisonOpen.value=false
  data.value=null
  aiMessages.value=[]
  aiBusy.value=false
  aiError.value=''
  comparisons.value=[]
  positions.clear()
  readyPage.value = null
  navigation++
  redoKey=''
  try {
    const review=await suiteWorkflow.review(id)
    if (!alive || g!==generation) return
    data.value=review
    const compare=await suiteWorkflow.compare(id)
    if (!alive || g!==generation) return
    comparisons.value=compare.attempts || []
  } catch (e) {
    if (g===generation) error.value=e.message
  } finally {
    if (g===generation) loading.value=false
  }
  if (alive && g===generation && suite.value?.status==='completed') void loadAi(id,g)
}
async function loadAi(id,g) {
  try {
    const enabled=await readingCoachSettingsApi.getEnabled()
    const cached=await suiteWorkflow.aiReview(id)
    if (!alive || g!==generation) return
    aiEnabled.value=enabled
    showAi(cached)
    if (!aiMessages.value.length && cached.thread?.lastError) {
      aiError.value=cached.thread.lastError.message || t('reading.suite-ai-last-run-incomplete')
    } else if (!aiMessages.value.length && enabled) void runAi()
  } catch (e) {
    if (alive && g===generation) aiError.value=e.message || t('reading.suite-ai-temporarily-unavailable')
  }
}
async function restart() {
  if (resetDisabled.value) return
  restarting.value = true
  restartError.value = ''
  const suiteId = props.sessionId
  try {
    redoKey ||= `suite-redo-${crypto.randomUUID()}`
    const s = await suiteWorkflow.restart({ suiteId, flowMode: suite.value.flowMode, idempotencyKey: redoKey })
    if (!alive || suiteId !== props.sessionId) return
    await router.push({ name: 'PracticeReading', params: { assetId: s.sequence[0].assetId },
      query: { suiteSessionId: s.sessionId, suiteStart: '1' } })
  } catch (failure) {
    if (alive && suiteId === props.sessionId) restartError.value = failure.message
  } finally {
    restarting.value = false
  }
}
onMounted(load)
watch(() => props.sessionId, load)
onBeforeUnmount(() => {
  alive = false
  generation++
  navigation++
  readyPage.value = null
  positions.clear()
})
</script>
<style scoped>
.suite-review{min-width:0;height:100dvh;display:flex;flex-direction:column;overflow:hidden;background:var(--anth-canvas)}
.suite-review-notice{margin:8px 16px;padding:8px 12px;border:1px solid var(--anth-border);border-radius:8px;background:var(--anth-surface-raised);color:var(--anth-ink);font-size:14px;line-height:1.5}
.suite-review-notice.is-error{border-color:var(--anth-danger);background:var(--anth-danger-soft);color:var(--anth-danger)}
.suite-review .btn-text{padding:2px 8px;border:1px solid currentColor;border-radius:6px;background:transparent;color:inherit;font:inherit;cursor:pointer}
.suite-review .btn-text:disabled{opacity:.5;cursor:not-allowed}
.suite-review-title{margin:0;font-size:16px;white-space:nowrap}
.suite-review-history{color:inherit;padding:8px;white-space:nowrap}
.suite-review-fallback-header,.suite-ai-references{display:flex;gap:12px;align-items:center;flex-wrap:wrap}
.suite-review-fallback-header{justify-content:space-between;padding:12px 16px}
.suite-review-fallback{min-height:0;display:flex;flex-direction:column;flex:1}
.suite-review-fallback-footer{padding:8px 16px;text-align:right}
.suite-review-details{grid-row:2;display:flex;align-items:flex-start;gap:24px;padding:8px 16px;border-bottom:1px solid var(--anth-card-border,#ddd)}
.suite-review-details details{min-width:0;max-height:40dvh;overflow:auto}
.suite-review-details details[open]{flex:1}
.suite-review-details summary{cursor:pointer;font-weight:600}
.suite-review-unavailable{padding:12px 24px;overflow:auto;min-height:0;flex:1}.suite-review-unavailable nav{display:flex;gap:12px;margin-top:12px}
.suite-ai-content{white-space:pre-wrap;line-height:1.7;max-width:1100px}.suite-review table{border-collapse:collapse;width:100%;text-align:left}.suite-review th,.suite-review td{padding:8px;border-bottom:1px solid #ddd}
.suite-review :deep(#runified-root){position:relative;inset:auto;z-index:0;height:auto;flex:1;min-height:0;grid-template-rows:var(--header-height) auto auto minmax(0,1fr) var(--footer-height)}
.suite-review :deep(.candidate-details){flex-direction:row;align-items:center;justify-content:flex-start;gap:12px}
.suite-review :deep(.runified > .header){position:relative}
.suite-review :deep(.sub-header-bar){grid-row:3}
.suite-review :deep(.runified .shell){grid-row:4;min-height:0}
.suite-review :deep(.practice-nav){grid-row:5}
@media(max-width:700px){.suite-review-details{gap:12px}.suite-review :deep(.candidate-details){gap:8px}}
</style>
