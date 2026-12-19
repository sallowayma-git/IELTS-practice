<script setup>
import { computed, onMounted, ref, shallowRef, watch } from 'vue'
import { onBeforeRouteLeave, useRoute } from 'vue-router'
import { expressions, readProgress, saveStudy } from '@/api/expressions.js'
import { t } from '@/i18n/index.js'
import { expressionLabel, expressionTitle } from '@/modules/reading-recall/labels.js'
import { getReadingAssetPayload } from '@/api/reading-repository.js'
import { buildRecall } from '@/modules/reading-recall/buildRecall.js'
import { bundledContext, catalog, choicePool, shuffled, record, status, contextFor } from '@/modules/reading-recall/expressions.js'
import ExpressionRound from '@/modules/reading-recall/ExpressionRound.vue'
import ExpressionReports from '@/modules/reading-recall/ExpressionReports.vue'

const route = useRoute()
const words = ref(!!route.query.words)
const reports = ref(!!route.query.reports)
const bank = shallowRef([])
const modes = computed(() => words.value ? ['meaning', 'timed'] : ['locate', 'choice', 'timed'])
const mode = ref(modes.value[0])
const level = ref('basic')
const hint = computed(() => mode.value === 'meaning' ? 'choice' : mode.value)
const reverse = ref(false)
const size = ref(10)
const mask = ref('')
const reveal = ref('')
const page = ref(0)
const detail = shallowRef(null)
const round = shallowRef(null)
const loading = ref(!reports.value)
const busy = ref(false)
const error = ref('')
const failedChange = shallowRef(null)
const progress = ref(null)
const latestReport = shallowRef(null)
const now = ref(Date.now())
onBeforeRouteLeave(() => !busy.value && !failedChange.value)
const filters = ref({})
const filterLabels = {
  difficulty: 'expressions.difficulty', kind: 'expressions.kind',
  frequency: 'expressions.frequency', state: 'expressions.state'
}
const visible = computed(() => {
  const f = filters.value
  const text = f.search?.trim().toLowerCase()
  return bank.value.filter(r => {
    if (text && ![r.from, r.to, r.why, r.title].join(' ').toLowerCase().includes(text)) return false
    if (['category','source','sourceId','kind','difficulty'].some(k => f[k] && f[k] !== r[k])) return false
    if (f.frequency === 'repeated' && r.sources.size < 2 && !(r.detail?.articleCount >= 2)) return false
    if (f.frequency === 'core' && !r.core) return false
    if (f.frequency === 'high' && r.frequency !== 'high') return false
    if (!f.state) return true
    const p = progress.value[r.key]
    if (f.state === 'favourite') return p?.star
    if (f.state === 'mistakes') return p?.hits < p?.attempts
    return status(p, now.value) === f.state
  })
})
const options = computed(() => {
  const values = key => [...new Set(bank.value.map(r => r[key]).filter(Boolean))]
  return {
    source: values('source'), category: values('category'), difficulty: values('difficulty'), kind: values('kind'),
    state: ['new', 'learning', 'due', 'mastered', 'mistakes', 'favourite'],
    frequency: ['high', 'repeated', 'core']
  }
})
const articles = computed(() => [...new Map(bank.value.filter(r => (r.source === 'reading' || r.detail?.articleCount != null) &&
  (!filters.value.source || filters.value.source === r.source) &&
  (!filters.value.category || r.category === filters.value.category)).map(r => [r.sourceId,r.title]))])
const unique = rows => [...new Map(rows.map(row => [row.key, row])).values()]
const concepts = computed(() => unique(bank.value))
const forwardChoices = computed(() => choicePool(concepts.value))
const reverseChoices = computed(() => choicePool(concepts.value, true))
const eligible = computed(() => unique(visible.value.filter(r =>
  mode.value !== 'locate' || (r.source === 'reading' && (r.id || (level.value !== 'exam' && r.detail?.passage)))
)))
const count = computed(() => Math.min(eligible.value.length, Math.max(0, Math.floor(Number(size.value) || 0))))
const stats = computed(() => {
  const totals = { mastered:0, due:0, today:0, hits:0, attempts:0 }
  const today = new Date(now.value).toDateString()
  for (const r of concepts.value) {
    const p = progress.value[r.key]
    if (!p?.attempts) continue
    const state = status(p, now.value)
    totals.mastered += Number(state === 'mastered')
    totals.due += Number(state === 'due')
    totals.today += p.date === today ? p.today : 0
    totals.hits += p.hits
    totals.attempts += p.attempts
  }
  return totals
})
watch(visible, () => { page.value = 0; reveal.value = '' })
async function load(asWords) {
  loading.value = true
  words.value = asWords
  mode.value = modes.value[0]
  filters.value = {}
  reverse.value = false
  detail.value = null
  error.value = ''
  try {
    const [entries, saved] = await Promise.all([expressions(null, asWords), progress.value ?? readProgress()])
    bank.value = catalog(entries)
    progress.value = saved
  } catch {
    error.value = 'expressions.cannot-load'
  } finally {
    loading.value = false
  }
}
async function save(change) {
  busy.value = true
  try {
    await saveStudy(change)
    failedChange.value = null
  } catch {
    failedChange.value = change
  } finally {
    busy.value = false
  }
}
function star(row) {
  const p = progress.value[row.key]
  progress.value[row.key] = { ...p, star: !p?.star }
  save({identity:row.key, state:progress.value[row.key]})
}
function answer(row, correct) {
  now.value = Date.now()
  progress.value[row.key] = record(progress.value[row.key], correct, now.value)
  save({identity:row.key, state:progress.value[row.key]})
}
function start() {
  const pool = shuffled(eligible.value)
  const startTime = Date.now()
  const priority = row => progress.value[row.key]?.due ?? startTime
  pool.sort((a,b) => priority(a) - priority(b))
  const reversed = mode.value === 'choice' && reverse.value
  round.value = { mode: mode.value, rows: pool.slice(0,count.value), level: level.value,
    reverse: reversed, choicePool: mode.value === 'locate' ? null : reversed ? reverseChoices.value : forwardChoices.value }
  window.scrollTo(0,0)
}
function finish(report) {
  round.value = null
  if (!report.results.length) return
  latestReport.value = { ...report, words:words.value }
  reports.value = true
  save(latestReport.value)
}
function closeReports() {
  reports.value = false
  latestReport.value = null
  if (progress.value === null) load(words.value)
}
async function inspect(row) {
  if (row.detail) {
    detail.value = {row, ...bundledContext(row)}
    return
  }
  detail.value = {row}
  try {
    const {payload} = await getReadingAssetPayload(row.sourceId)
    if (detail.value?.row === row) detail.value = { row, ...contextFor(row, buildRecall(payload), false) }
  } catch {
    if (detail.value?.row === row) detail.value = {row, unavailable: true}
  }
}
onMounted(() => { if (!reports.value) load(words.value) })
</script>

<template>
  <main class="expressions">
    <p v-if="failedChange" role="alert">{{ t('expressions.unsaved') }}
      <button :disabled="busy" @click="save(failedChange)">{{ t('expressions.retry-save') }}</button>
      <button :disabled="busy" @click="failedChange=null">{{ t('expressions.skip-save') }}</button>
    </p>
    <p v-if="loading" role="status">{{ t('expressions.loading') }}</p>
    <p v-else-if="error" role="alert">{{ t(error) }} <button @click="load(words)">{{ t('common.retry') }}</button></p>
    <ExpressionRound v-else-if="round" :round="round" :busy="busy || !!failedChange" @answer="answer" @finish="finish" />
    <p v-else-if="reports && busy" role="status">{{ t('expressions.saving') }}</p>
    <ExpressionReports v-else-if="reports" :latest="latestReport" @close="closeReports" />
    <template v-else>
      <div class="row">
        <RouterLink to="/?view=more">← {{ t('expressions.more') }}</RouterLink>
        <button :disabled="busy || !!failedChange" @click="load(!words)">{{ t(words ? 'expressions.pairs' : 'expressions.words') }}</button>
        <button :disabled="busy || !!failedChange" @click="reports=true">{{ t('expressions.history') }}</button>
      </div>
      <h1>{{ t(words ? 'expressions.words' : 'expressions.pairs') }}</h1>
      <div class="row stats">
        <span>{{ t('expressions.state.mastered') }} <b>{{ stats.mastered }} / {{ concepts.length }}</b></span>
        <span>{{ t('expressions.state.due') }} <b>{{ stats.due }}</b></span>
        <span>{{ t('expressions.today') }} <b>{{ stats.today }}</b></span>
        <span>{{ t('expressions.accuracy') }} <b>{{ stats.attempts ? Math.round(100*stats.hits/stats.attempts)+'%' : '—' }}</b></span>
      </div>
      <section class="sheet">
        <div class="row">
          <button v-for="m in modes" :key="m" :aria-pressed="mode===m" @click="mode=m">{{ expressionLabel('mode', m) }}</button>
          <select v-if="mode==='locate'" v-model="level" :aria-label="t('expressions.locate-difficulty')">
            <option v-for="id in ['basic', 'advanced', 'exam']" :key="id" :value="id">{{ expressionLabel('difficulty', id) }}</option>
          </select>
          <select v-if="mode==='choice'" v-model="reverse" :aria-label="t('expressions.direction')">
            <option :value="false">{{ t('expressions.forward') }}</option>
            <option :value="true">{{ t('expressions.reverse') }}</option>
          </select>
          <label>{{ t('expressions.size') }} <input type="number" min="1" :max="eligible.length" v-model.number="size" list="sizes"></label>
          <datalist id="sizes"><option value="10"/><option value="20"/><option value="50"/></datalist>
          <button class="primary" :disabled="!count || busy || !!failedChange" @click="start">{{ t('expressions.start', { count }) }}</button>
        </div>
        <small>{{ expressionLabel('hint', hint) }} {{ t('expressions.mastery') }}</small>
      </section>
      <h2>{{ t('expressions.library') }} · {{ visible.length }}</h2>
      <div class="row">
        <input v-model="filters.search" type="search" :placeholder="t('expressions.search')" :aria-label="t('expressions.search')">
        <select v-model="mask" :aria-label="t('expressions.mask')">
          <option value="">{{ t('expressions.show-both') }}</option>
          <option value="to">{{ t('expressions.hide-right') }}</option>
          <option value="from">{{ t('expressions.hide-left') }}</option>
        </select>
        <select v-model="filters.source" :aria-label="t('expressions.source')" @change="filters.sourceId=undefined">
          <option :value="undefined">{{ t('expressions.all-sources') }}</option>
          <option v-for="s in options.source" :key="s" :value="s">{{ expressionLabel('source', s) }}</option>
        </select>
        <select v-model="filters.category" :aria-label="t('expressions.category')" @change="filters.sourceId=undefined">
          <option :value="undefined">{{ t('expressions.all-categories') }}</option>
          <option v-for="s in options.category" :key="s" :value="s">{{ s }}</option>
        </select>
        <select v-model="filters.sourceId" :aria-label="t('expressions.title')">
          <option :value="undefined">{{ t('expressions.all-titles') }}</option>
          <option v-for="[key,title] in articles" :key="key" :value="key">{{ title }}</option>
        </select>
        <select v-for="(label,key) in filterLabels" :key="key" v-model="filters[key]" :aria-label="t(label)">
          <option :value="undefined">{{ t(label) }}</option>
          <option v-for="s in options[key]" :key="s" :value="s">{{ expressionLabel(key, s) }}</option>
        </select>
        <button @click="filters={}">{{ t('expressions.clear-filters') }}</button>
      </div>
      <p v-if="!visible.length">{{ t('expressions.no-match') }}</p>
      <article v-for="r in visible.slice(page*20,page*20+20)" :key="r.occurrence">
        <div v-for="side in ['from','to']" :key="side">
          <button v-if="mask===side && reveal!==r.key" @click="reveal=r.key">{{ t('expressions.reveal') }}</button>
          <b v-else>{{ r[side] }}</b>
        </div>
        <div>
          <button v-if="r.detail?.passage || (r.source==='reading' && r.id)" class="link" @click="inspect(r)">{{ expressionTitle(r) }}{{ r.id ? ' · ' + r.id : '' }}</button>
          <RouterLink v-else-if="r.source==='writing'" :to="{name:'Result',params:{sessionId:r.sourceId}}">{{ expressionTitle(r) }}</RouterLink>
          <span v-else>{{ expressionLabel('source', r.source) }} · {{ expressionTitle(r) }}</span>
          <small v-if="r.detail?.phonetic && !mask">{{ r.detail.pos }} {{ r.detail.phonetic }} {{ r.detail.extra }}</small>
          <small>{{ expressionLabel('kind', r.kind) }} · {{ expressionLabel('state', status(progress[r.key],now)) }} {{ !mask || reveal===r.key ? r.why : '' }}</small>
        </div>
        <button :disabled="busy || !!failedChange" :aria-pressed="!!progress[r.key]?.star" @click="star(r)">{{ t(progress[r.key]?.star ? 'expressions.favourited' : 'expressions.state.favourite') }}</button>
      </article>
      <div class="row" v-if="visible.length">
        <button :disabled="!page" @click="page--">{{ t('expressions.previous') }}</button>{{ page+1 }} / {{ Math.ceil(visible.length/20) }}
        <button :disabled="(page+1)*20>=visible.length" @click="page++">{{ t('expressions.next') }}</button>
      </div>
      <section v-if="detail" class="sheet detail" role="dialog" :aria-label="t('expressions.origin')">
        <button @click="detail=null">{{ t('common.close') }}</button>
        <h2>{{ detail.row.from }} → {{ detail.row.to }}</h2>
        <p>{{ expressionTitle(detail.row) }}</p>
        <p>{{ detail.unavailable ? t('expressions.cannot-read-question') : detail.stem }}</p>
        <p>{{ detail.passage }}</p><b>{{ detail.row.why }}</b>
        <p>{{ detail.question?.answer }} {{ detail.question?.explanation || detail.explanation }}</p>
        <details v-if="detail.row.detail?.other">
          <summary>{{ t('expressions.other-origin') }} · {{ detail.row.detail.other.title }}</summary>
          <p>{{ detail.row.detail.other.passage }}</p>
          <p>{{ detail.row.detail.other.gist }}</p>
          <p>{{ detail.row.detail.other.logic }}</p>
        </details>
        <RouterLink v-if="detail.row.id" :to="{name:'ReadingRecall',params:{assetId:detail.row.sourceId},query:{question:detail.row.id}}">{{ t('expressions.open-question') }} →</RouterLink>
      </section>
    </template>
  </main>
</template>

<style scoped>
.expressions {
  max-width:1160px; margin:auto; padding:32px 24px 80px; line-height:1.6; overflow-wrap:anywhere;
  color:var(--anth-ink);
}
h1,h2 { margin:22px 0 12px; }
.expressions :deep(.row) { display:flex; align-items:center; gap:10px; flex-wrap:wrap; margin:12px 0; }
.expressions :deep(.sheet) { background:var(--anth-surface); border:1px solid var(--anth-rule); border-radius:var(--anth-radius-card); padding:22px; margin:20px 0; }
.expressions :deep(:is(button,input,select)) { max-width:100%; color:inherit; border-radius:var(--anth-radius-control); padding:8px 12px; background:transparent; border:1px solid var(--anth-rule-strong); font:inherit; }
.expressions :deep(button),summary,select { cursor:pointer; }
select { width:auto; max-width:235px !important; }
option { background:var(--anth-surface-raised); color:var(--anth-ink); }
input[type=number] { width:90px; }
.expressions :deep(button:disabled) { cursor:default; opacity:.55; }
.expressions :deep(button:hover:not(:disabled)),button[aria-pressed=true] { border-color:var(--anth-accent); color:var(--anth-accent); }
.expressions :deep(button.primary:not(:hover)),.expressions :deep(button.primary:hover:not(:disabled)) { background:var(--anth-accent-fill); color:var(--anth-accent-contrast); margin-left:auto; }
.stats { justify-content:space-between; }
.stats b { font-size:22px; margin-left:8px; }
article { display:grid; grid-template-columns:1fr 1fr 1.2fr auto; gap:16px; align-items:center; padding:18px 0; border-bottom:1px solid var(--anth-rule); }
article b { font-size:18px; }
small { display:block; color:var(--anth-ink-muted); }
button.link,a { color:var(--anth-accent); text-align:left; padding:0; border:none; }
.detail.sheet { position:fixed; inset:10% 8%; z-index:100; overflow:auto; box-shadow:0 0 0 100vmax var(--anth-scrim); }
@media(max-width:700px) { article { grid-template-columns:1fr 1fr; } }
</style>
