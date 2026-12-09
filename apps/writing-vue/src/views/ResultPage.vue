<script setup>
import { computed, nextTick, onBeforeUnmount, ref, watch } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import { essays } from '@/api/client.js'
import { listVocab, upsertVocab } from '@/api/enrichment-repository.js'
import { generateLexical } from '@/api/writing-repository.js'
import DoodleIcon from '@/components/DoodleIcon.vue'
import HistoryExitLink from '@/modules/history/components/HistoryExitLink.vue'
import { historyReturnPath } from '@/modules/history/return.js'
import { loadVocabulary } from '@/modules/vocabulary/loadVocabulary.js'
import { vocabularyKey } from '@/modules/vocabulary/vocabFileIO.js'
import { criterionForWritingIssue } from '@/modules/writing/criterion-map.js'
import { errorKindLabel } from '@/modules/writing/errorKinds.js'
import AnnotatedEssay from '@/modules/writing/components/AnnotatedEssay.vue'
import AnnotationCard from '@/modules/writing/components/AnnotationCard.vue'
import SynonymCard from '@/modules/writing/components/SynonymCard.vue'
import UpgradeCard from '@/modules/writing/components/UpgradeCard.vue'
import TopicGroupCard from '@/modules/writing/components/TopicGroupCard.vue'
import WritingCoachPanel from '@/modules/writing/components/WritingCoachPanel.vue'
import { apiKeySettingsRoute } from '@/utils/api-key-recovery.js'
import WritingInsightTabs from '@/modules/writing/components/WritingInsightTabs.vue'
import {
  BAND_RATIONALE_LABELS,
  TASK_ANALYSIS_LABELS,
  buildEvaluationView,
  describeScoreConfidence,
  formatLabeledEntries
} from '@/utils/evaluation-result.js'

const props = defineProps({ sessionId: { type: String, required: true } })
const route = useRoute()
const router = useRouter()
const historyBack = computed(() => historyReturnPath(route))
const detail = ref(null)
const loading = ref(false)
const loadError = ref('')
const page = ref(null)
const annotatedEssay = ref(null)
const activeTab = ref('annotations')
const activeMark = ref(null)
const lexical = ref(null)
const generating = ref(false)
const lexicalError = ref('')
const actionMessage = ref('')
const savedTerms = ref(new Set())
const termWrites = ref(new Map())
let requestSequence = 0
let vocabularyRequest

const rawEssay = computed(() => detail.value?.contentText ?? detail.value?.content ?? '')
const view = computed(() => buildEvaluationView(detail.value?.evaluation, {
  essay: rawEssay.value,
  total_score: detail.value?.total_score,
  topic_text: detail.value?.topic_text,
  topic_source: detail.value?.topic_source
}))
const task1 = computed(() => detail.value?.task_type === 'task1')
const chartFacts = computed(() => detail.value?.chartFacts ?? '')
const chartImage = computed(() => {
  const value = detail.value?.chartImage
  return typeof value === 'string' && /^data:image\/(?:png|jpe?g|webp);base64,[a-z\d+/]+={0,2}$/i.test(value)
    ? value
    : ''
})
const bankOnly = computed(() => lexical.value?.source === 'bank_only')
const offlineScore = computed(() => detail.value?.evaluationProvider === 'deterministic')
const lexicalMissing = computed(() => view.value.raw.degradation?.missing?.includes('lexical') === true)
const confidence = computed(() => describeScoreConfidence(view.value.scoreConfidence))
const taskAnalysis = computed(() => formatLabeledEntries(view.value.taskAnalysis, TASK_ANALYSIS_LABELS))
const topicText = computed(() => view.value.topicText || detail.value?.display_topic_title || '')
const strengths = computed(() => view.value.raw.feedback?.strengths ?? view.value.overallFeedback)
const priority = computed(() => view.value.raw.feedback?.priority)
const practice = computed(() => view.value.raw.feedback?.practice)
const plan = computed(() => view.value.improvementPlan)
const criteriaRows = computed(() => [
  ['task', 'task_achievement', task1.value ? '任务完成' : '任务回应', task1.value ? 'TA' : 'TR'],
  ['coherence', 'coherence_cohesion', '连贯与衔接', 'CC'],
  ['lexical', 'lexical_resource', '词汇丰富度', 'LR'],
  ['grammar', 'grammatical_range', '语法范围与准确性', 'GRA']
].map(([key, scoreKey, label, code]) => ({
  key, scoreKey, label, code,
  band: view.value.score[scoreKey],
  rationale: view.value.bandRationale[scoreKey],
  advice: view.value.raw.feedback?.criteria?.[key] || []
})))
const supplementalRationale = computed(() => {
  const standardKeys = new Set(criteriaRows.value.map(row => row.scoreKey))
  const entries = Object.entries(view.value.bandRationale).filter(([key]) => !standardKeys.has(key))
  return formatLabeledEntries(Object.fromEntries(entries), BAND_RATIONALE_LABELS)
})
function annotationTone(item) {
  if (item.polarity === 'good') return 'good'
  return criterionForWritingIssue(item.kind) ?? 'other'
}
function annotationLabel(item) {
  if (item.kind === 'data_accuracy') return item.polarity === 'good' ? '数据准确' : '数据错误'
  return errorKindLabel(item.kind)
}
const annotations = computed(() => view.value.annotations.filter(item =>
  item.kind !== 'data_accuracy' || (task1.value && chartFacts.value && !offlineScore.value)
))
const synonyms = computed(() => lexical.value?.synonyms ?? [])
const upgrades = computed(() => lexical.value?.upgrades ?? [])
const topics = computed(() => lexical.value?.topics ?? [])
const counts = computed(() => ({
  annotations: annotations.value.length, synonyms: synonyms.value.length,
  upgrades: upgrades.value.length, topics: topics.value.length
}))
const cardId = (tab, index) => `writing-${tab}-${index}`
function markFor(tab, index, start, end, tone, chunkIndex = -1) {
  const id = cardId(tab, index)
  return { id: chunkIndex === -1 ? id : `${id}-${chunkIndex}`, cardId: id, start, end, tone, chunkIndex }
}
const marks = computed(() => {
  switch (activeTab.value) {
    case 'annotations':
      return annotations.value.map((item, i) => markFor('annotations', i, item.start, item.end, annotationTone(item)))
    case 'synonyms':
      return synonyms.value.map((item, i) => markFor('synonyms', i, item.start, item.end, 'synonym'))
    case 'upgrades':
      return upgrades.value.map((item, i) => markFor('upgrades', i, item.start, item.end, 'upgrade'))
    case 'topics':
      return topics.value.flatMap((group, i) => group.chunks.flatMap((chunk, j) =>
        chunk.used ? [markFor('topics', i, ...chunk.used, 'topic', j)] : []
      ))
    default: return []
  }
})
const active = (tab, index) => activeMark.value?.cardId === cardId(tab, index)

watch(activeTab, () => { activeMark.value = null })
watch(() => props.sessionId, loadResult, { immediate: true })
onBeforeUnmount(() => { requestSequence++ })

async function loadResult() {
  const sequence = ++requestSequence
  const attemptId = props.sessionId
  loading.value = true
  loadError.value = ''
  detail.value = null
  lexical.value = null
  generating.value = false
  activeTab.value = 'annotations'
  activeMark.value = null
  lexicalError.value = ''
  actionMessage.value = ''
  savedTerms.value = new Set()
  termWrites.value = new Map()
  vocabularyRequest = null
  readSavedTerms().catch(() => {})
  try {
    const result = await essays.getById(attemptId)
    if (sequence !== requestSequence) return
    if (!result) throw new Error('找不到这篇作文的评测记录。')
    detail.value = result
    lexical.value = view.value.raw.lexical ?? null
  } catch (error) {
    if (sequence === requestSequence) loadError.value = error?.message || '本地评测记录读取失败。'
  } finally {
    if (sequence === requestSequence) loading.value = false
  }
}

async function selectMark(mark) {
  const sequence = requestSequence
  activeMark.value = mark
  await nextTick()
  if (sequence !== requestSequence) return
  const card = page.value?.querySelector(`#${mark.cardId}`)
  card?.focus({ preventScroll: true })
  card?.scrollIntoView({ block: 'nearest', inline: 'nearest' })
}

async function selectCard(tab, index, chunkIndex = -1) {
  const id = cardId(tab, index)
  const mark = marks.value.find(item => item.cardId === id && item.chunkIndex === chunkIndex)
  if (!mark) return
  const sequence = requestSequence
  activeMark.value = mark
  await nextTick()
  if (sequence === requestSequence) annotatedEssay.value?.focusMark(mark.id)
}

async function runLexical() {
  if (generating.value) return
  const sequence = requestSequence
  generating.value = true
  lexicalError.value = ''
  try {
    const result = await generateLexical(props.sessionId, { force: Boolean(lexical.value) })
    if (sequence === requestSequence) {
      lexical.value = result
      activeMark.value = null
    }
  } catch (error) {
    if (sequence === requestSequence) lexicalError.value = error?.message || '暂时无法生成词汇分析。'
  } finally {
    if (sequence === requestSequence) generating.value = false
  }
}

const termKey = vocabularyKey
const isSaved = term => savedTerms.value.has(termKey(term))
const isSaving = term => termWrites.value.has(termKey(term))

function readSavedTerms() {
  if (vocabularyRequest) return vocabularyRequest
  const saved = savedTerms.value
  const request = loadVocabulary(async (limit, offset) => (await listVocab(limit, offset)).items)
    .then(items => {
      for (const item of items) saved.add(item.normalizedTerm || termKey(item.term))
    })
    .catch(error => {
      if (vocabularyRequest === request) vocabularyRequest = null
      throw error
    })
  vocabularyRequest = request
  return request
}

function writeTerm(entry, attemptId) {
  const key = termKey(entry.term)
  if (!key || isSaved(entry.term)) return Promise.resolve()
  if (termWrites.value.has(key)) return termWrites.value.get(key)
  const saved = savedTerms.value
  const pending = termWrites.value
  const promise = readSavedTerms().then(async () => {
    if (saved.has(key)) return
    await upsertVocab({
      term: entry.term,
      definition: entry.definition || null,
      partOfSpeech: entry.partOfSpeech || null,
      example: entry.example || null,
      tags: ['writing', entry.tag],
      sourceAttemptId: attemptId
    })
    saved.add(key)
  }).finally(() => { pending.delete(key) })
  pending.set(key, promise)
  return promise
}

async function saveEntries(entries) {
  const sequence = requestSequence
  const attemptId = props.sessionId
  actionMessage.value = ''
  const outcomes = await Promise.allSettled(entries.map(entry => writeTerm(entry, attemptId)))
  if (sequence !== requestSequence) return
  const failures = outcomes.filter(outcome => outcome.status === 'rejected').length
  actionMessage.value = failures
    ? `已加入 ${outcomes.length - failures} 项，${failures} 项未能加入。可以重试未加入的词条。`
    : '已加入生词本。'
}
const saveSynonym = item => saveEntries([{ term: item.term, definition: item.gloss, partOfSpeech: item.pos, example: item.example, tag: 'synonym' }])
const saveUpgrade = item => saveEntries([{ term: item.target, example: item.example, tag: 'upgrade' }])
const saveGroup = group => saveEntries(group.chunks.filter(chunk => !isSaved(chunk.text)).map(chunk => ({
  term: chunk.text, definition: chunk.gloss, example: chunk.example, tag: `topic:${group.key}`
})))

async function copyFix(text) {
  const sequence = requestSequence
  try {
    await navigator.clipboard.writeText(text)
    if (sequence === requestSequence) actionMessage.value = '已复制改法。'
  } catch {
    if (sequence === requestSequence) actionMessage.value = '无法访问剪贴板。可以选中改法手动复制。'
  }
}

const writeNew = () => router.push({ name: 'Compose' })
</script>

<template>
  <div ref="page" class="result-page atlas-result">
    <header class="page-header has-rule">
      <div class="page-header-top">
        <div>
          <h1 class="display-heading">评测结果</h1>
          <p v-if="detail" class="section-meta">IELTS 写作 · {{ detail.wordCount }} 词</p>
        </div>
        <div class="page-header-actions">
          <HistoryExitLink v-if="historyBack" class="btn btn-secondary" data-history-back>
            <template #history><DoodleIcon name="left" tone="sky" /> 返回历史</template>
          </HistoryExitLink>
          <button class="btn btn-primary" type="button" @click="writeNew">再写一篇</button>
        </div>
      </div>
    </header>
    <p v-if="loading" role="status">正在读取评测结果…</p>
    <section v-else-if="loadError" class="card result-error" role="alert">
      <h2>无法加载评测结果</h2>
      <p>{{ loadError }}</p>
      <button class="btn btn-secondary" type="button" @click="loadResult">重试加载</button>
    </section>
    <div v-else-if="detail" class="result-grid">
      <section class="card score-panel" aria-labelledby="writing-score-heading" data-writing-score>
        <div class="score-heading">
          <h2 id="writing-score-heading">总分 Band</h2>
          <strong class="t-display t-num score-total">{{ view.score.total_score ?? '—' }}</strong>
        </div>
        <p v-if="offlineScore" class="inline-message inline-message-info">离线估分，仅供参考。</p>
        <p v-if="task1 && !chartFacts" class="inline-message inline-message-warning">本题没有图表数据，数据准确性未核对</p>
        <p v-else-if="task1 && offlineScore" class="inline-message inline-message-info">离线评测未核对数据准确性。</p>
        <p v-if="confidence" class="section-meta" :data-confidence-agreed="view.scoreConfidence.agreed">{{ confidence }}</p>

        <div class="criteria-grid">
          <details v-for="row in criteriaRows" :key="row.key" class="criterion">
            <summary>
              <span>{{ row.label }} <span class="tag tag-neutral">{{ row.code }}</span></span>
              <strong class="t-num">{{ row.band ?? '—' }}</strong>
            </summary>
            <div v-if="row.rationale || row.advice.length" class="criterion-body">
              <h3 v-if="row.rationale">评分依据</h3>
              <p v-if="row.rationale">{{ row.rationale }}</p>
              <h3 v-if="row.advice.length">怎么提升</h3>
              <ul v-if="row.advice.length"><li v-for="(text, i) in row.advice" :key="i">{{ text }}</li></ul>
            </div>
            <p v-else class="section-meta">本次评测未提供该项详解。</p>
          </details>
        </div>

        <details v-if="supplementalRationale.length" class="criterion">
          <summary>补充评分依据</summary>
          <dl class="criterion-body">
            <template v-for="entry in supplementalRationale" :key="entry.label">
              <dt>{{ entry.label }}</dt><dd>{{ entry.value }}</dd>
            </template>
          </dl>
        </details>
        <div v-if="view.reviewDegraded" class="inline-message inline-message-warning degraded-note">
          <p>本次详解未完整生成，评分仍可查看。</p>
          <router-link v-if="view.reviewSuggestApiKey" class="btn btn-link btn-sm" :to="apiKeySettingsRoute">改用 API Key 配置 →</router-link>
        </div>
        <div v-if="strengths || priority || plan.length || practice" class="summary-grid">
          <section v-if="strengths"><h3>优点</h3><p>{{ strengths }}</p></section>
          <section v-if="priority"><h3>改进重点</h3><p>{{ priority }}</p></section>
          <section v-if="plan.length"><h3>提分计划</h3><ol><li v-for="(item, i) in plan" :key="i">{{ item }}</li></ol></section>
          <section v-if="practice"><h3>10 分钟练习</h3><p>{{ practice }}</p></section>
        </div>
        <section v-if="view.ceilings.length" class="inline-message inline-message-warning ceiling-note">
          <h3>评分封顶说明</h3>
          <ul><li v-for="item in view.ceilings" :key="item">{{ item }}</li></ul>
        </section>
      </section>

      <section class="card essay-panel" aria-labelledby="writing-essay-heading">
        <div v-if="topicText || (task1 && (chartImage || chartFacts))" class="topic-block">
          <h2>题目</h2>
          <p v-if="topicText" class="topic-text t-body-lg" lang="en">{{ topicText }}</p>
          <figure v-if="task1 && chartImage" data-writing-chart>
            <img :src="chartImage" alt="Task 1 题目图表">
          </figure>
          <details v-if="task1 && chartFacts" data-writing-chart-facts>
            <summary>图表数据</summary>
            <div class="chart-facts" lang="en">{{ chartFacts }}</div>
          </details>
        </div>
        <h2 id="writing-essay-heading">作文原文</h2>
        <AnnotatedEssay v-if="rawEssay" ref="annotatedEssay" :essay="rawEssay" :marks="marks"
          :active-mark-id="activeMark?.id ?? null" @select="selectMark" />
        <p v-else class="section-meta">没有找到作文正文。</p>
      </section>

      <section class="insights-panel" aria-label="写作反馈">
        <WritingInsightTabs v-model="activeTab" :counts="counts">
          <template #annotations>
            <div class="card-list">
              <AnnotationCard v-for="(item, i) in annotations" :key="cardId('annotations', i)"
                :item="item" :card-id="cardId('annotations', i)" :kind-label="annotationLabel(item)"
                :active="active('annotations', i)" @select="selectCard('annotations', i)" @copy="copyFix" />
              <p v-if="!annotations.length" class="card empty-note">{{ view.reviewDegraded ? '本次详解未生成批注。' : '本篇没有定位到可展示的批注。' }}</p>
            </div>
          </template>
          <template #synonyms>
            <div class="card-list">
              <SynonymCard v-for="(item, i) in synonyms" :key="cardId('synonyms', i)"
                :item="item" :card-id="cardId('synonyms', i)" :active="active('synonyms', i)"
                :saved="isSaved(item.term)" :saving="isSaving(item.term)"
                @select="selectCard('synonyms', i)" @save="saveSynonym" />
              <p v-if="lexical && !synonyms.length" class="card empty-note">{{ bankOnly ? '需要连接 AI 才能生成近义词。' : '本次没有可展示的近义词。' }}</p>
            </div>
          </template>
          <template #upgrades>
            <div class="card-list">
              <UpgradeCard v-for="(item, i) in upgrades" :key="cardId('upgrades', i)"
                :item="item" :card-id="cardId('upgrades', i)" :active="active('upgrades', i)"
                :saved="isSaved(item.target)" :saving="isSaving(item.target)"
                @select="selectCard('upgrades', i)" @save="saveUpgrade" />
              <p v-if="lexical && !upgrades.length" class="card empty-note">{{ bankOnly ? '需要连接 AI 才能生成高分词。' : '本次没有可展示的高分词。' }}</p>
            </div>
          </template>
          <template #topics>
            <div class="card-list">
              <TopicGroupCard v-for="(item, i) in topics" :key="item.key"
                :item="item" :card-id="cardId('topics', i)" :active="active('topics', i)"
                :active-chunk-index="active('topics', i) ? activeMark.chunkIndex : -1"
                :saved="item.chunks.length > 0 && item.chunks.every(chunk => isSaved(chunk.text))"
                :saving="item.chunks.some(chunk => isSaving(chunk.text))"
                @select="(_chunk, j) => selectCard('topics', i, j)" @save="saveGroup" />
              <p v-if="lexical && !topics.length" class="card empty-note">本次没有可展示的话题词伙。</p>
            </div>
          </template>
        </WritingInsightTabs>
        <div v-if="activeTab !== 'annotations'" class="lexical-tools">
          <p v-if="!lexical && lexicalMissing" class="section-meta">词汇分析没有生成</p>
          <button class="btn btn-secondary" type="button" :disabled="generating" @click="runLexical">
            {{ generating ? '正在生成…' : lexical || lexicalMissing ? '重新生成' : '生成词汇分析' }}
          </button>
          <p v-if="lexicalError" class="inline-message inline-message-error" role="alert">{{ lexicalError }}</p>
        </div>
        <p v-if="actionMessage" class="section-meta" role="status">{{ actionMessage }}</p>
      </section>

      <aside class="result-extras" aria-label="写作辅导和详评">
        <WritingCoachPanel :key="sessionId" :attempt-id="sessionId" :asset-id="detail.assetId ?? detail.asset_id ?? null" />
        <section v-if="view.reviewBlocks.length" class="card">
          <h2>段落详评</h2>
          <dl>
            <div v-for="(item, i) in view.reviewBlocks" :key="i">
              <dt>第 {{ (item.paragraph_index ?? i) + 1 }} 段</dt>
              <dd v-if="item.comment">{{ item.comment }}</dd>
              <dd v-if="item.analysis">{{ item.analysis }}</dd>
              <dd v-if="item.feedback">{{ item.feedback }}</dd>
            </div>
          </dl>
        </section>
        <section v-if="taskAnalysis.length" class="card">
          <h2>任务诊断</h2>
          <dl><div v-for="item in taskAnalysis" :key="item.label"><dt>{{ item.label }}</dt><dd>{{ item.value }}</dd></div></dl>
        </section>
      </aside>
    </div>
  </div>
</template>

<style scoped>
.result-page { width: 100%; max-width: 1680px; margin-inline: auto; }
.result-grid {
  display: grid;
  grid-template: "score" "essay" "insights" "extras";
  gap: var(--anth-space-5);
  align-items: start;
}
.score-panel { grid-area: score; }
.essay-panel { grid-area: essay; }
.insights-panel { grid-area: insights; min-width: 0; }
.result-extras { grid-area: extras; min-width: 0; }
.score-panel, .essay-panel, .result-error, .result-extras > .card { padding: var(--anth-space-5); min-width: 0; }
.score-heading, .criterion summary { display: flex; align-items: center; justify-content: space-between; gap: var(--anth-space-3); }
.criteria-grid, .summary-grid, .card-list, .result-extras, .lexical-tools { display: grid; gap: var(--anth-space-3); }
.criteria-grid, .summary-grid, .ceiling-note, .lexical-tools { margin-block-start: var(--anth-space-4); }
.criterion { padding-block: var(--anth-space-2); border-block-end: 1px solid var(--anth-rule); }
.criterion summary, [data-writing-chart-facts] summary { cursor: pointer; font-weight: var(--anth-weight-semibold); }
.criterion summary::before { content: '+'; color: var(--anth-accent-ink); }
.criterion[open] summary::before { content: '−'; }
.criterion summary > span { flex: 1; }
.criterion-body { margin-block-start: var(--anth-space-3); }
.topic-block { padding-block-end: var(--anth-space-4); margin-block-end: var(--anth-space-5); border-block-end: 1px solid var(--anth-rule); }
.topic-text, .chart-facts { white-space: pre-wrap; overflow-wrap: anywhere; }
[data-writing-chart] { margin: var(--anth-space-3) 0; }
[data-writing-chart] img { display: block; width: auto; max-width: 100%; max-height: 240px; object-fit: contain; }
.chart-facts { padding: var(--anth-space-3); margin-block-start: var(--anth-space-2); background: var(--anth-surface-sunken); }
.empty-note { padding: var(--anth-space-4); }
.lexical-tools { align-items: center; justify-items: start; }
.result-extras dl { display: grid; gap: var(--anth-space-3); margin-block-end: 0; }
.result-extras dt { font-weight: var(--anth-weight-semibold); }
.result-extras dd { margin: 0; }
.score-panel :is(p, li), .criterion, .result-extras { overflow-wrap: anywhere; }
.score-panel > .inline-message { margin-block-start: var(--anth-space-2); }
@media (min-width: 768px) {
  .result-grid {
    grid-template: "score score" auto "essay insights" auto "extras extras" auto / minmax(0, 1.1fr) minmax(0, 1fr);
  }
  .criteria-grid, .summary-grid { grid-template-columns: repeat(2, minmax(0, 1fr)); column-gap: var(--anth-space-6); }
}
@media (min-width: 1280px) {
  .result-grid {
    grid-template: "essay insights score" min-content "essay insights extras" 1fr / minmax(0, 1.15fr) minmax(0, 1fr) minmax(258px, 0.72fr);
  }
  .criteria-grid, .summary-grid { grid-template-columns: 1fr; }
}
</style>
