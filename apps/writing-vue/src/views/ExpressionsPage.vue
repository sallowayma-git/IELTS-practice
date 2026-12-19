<script setup>
import { computed, onMounted, ref, shallowRef, watch } from 'vue'
import { onBeforeRouteLeave, useRoute } from 'vue-router'
import { expressions, sources, readProgress, saveStudy } from '@/api/expressions.js'
import { getReadingAssetPayload } from '@/api/reading-repository.js'
import { buildRecall } from '@/modules/reading-recall/buildRecall.js'
import { bundledContext, catalog, choicePool, shuffled, record, status, contextFor } from '@/modules/reading-recall/expressions.js'
import ExpressionRound from '@/modules/reading-recall/ExpressionRound.vue'
import ExpressionReports from '@/modules/reading-recall/ExpressionReports.vue'

const route = useRoute()
const words = ref(!!route.query.words)
const reports = ref(!!route.query.reports)
const bank = shallowRef([])
const mode = ref(words.value ? '词义判断' : '原文定位')
const level = ref('基础')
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
const visible = computed(() => {
  const f = filters.value
  const text = f.search?.trim().toLowerCase()
  return bank.value.filter(r => {
    if (text && ![r.from, r.to, r.why, r.title].join(' ').toLowerCase().includes(text)) return false
    if (['category','source','sourceId','kind','difficulty'].some(k => f[k] && f[k] !== r[k])) return false
    if (f.frequency === '跨篇重复' && r.sources.size < 2 && !(r.detail?.articleCount >= 2)) return false
    if (f.frequency === '解题核心' && !r.core) return false
    if (f.frequency === '高频' && r.frequency !== 'high') return false
    if (!f.state) return true
    const p = progress.value[r.key]
    if (f.state === '收藏') return p?.star
    if (f.state === '历史错题') return p?.hits < p?.attempts
    return status(p, now.value) === f.state
  })
})
const options = computed(() => Object.fromEntries(['source', 'category', 'difficulty', 'kind'].map(key =>
  [key, [...new Set(bank.value.map(r => r[key]).filter(Boolean))]])))
const articles = computed(() => [...new Map(bank.value.filter(r => (r.source === 'reading' || r.detail?.articleCount != null) &&
  (!filters.value.source || filters.value.source === r.source) &&
  (!filters.value.category || r.category === filters.value.category)).map(r => [r.sourceId,r.title]))])
const unique = rows => [...new Map(rows.map(row => [row.key, row])).values()]
const concepts = computed(() => unique(bank.value))
const forwardChoices = computed(() => choicePool(concepts.value))
const reverseChoices = computed(() => choicePool(concepts.value, true))
const eligible = computed(() => unique(visible.value.filter(r =>
  mode.value !== '原文定位' || (r.source === 'reading' && (r.id || (level.value !== '实战' && r.detail?.passage)))
)))
const count = computed(() => Math.min(eligible.value.length, Math.max(0, Math.floor(Number(size.value) || 0))))
const stats = computed(() => {
  const totals = { mastered:0, due:0, today:0, hits:0, attempts:0 }
  for (const r of concepts.value) {
    const p = progress.value[r.key]
    if (!p?.attempts) continue
    const state = status(p, now.value)
    totals.mastered += Number(state === '已掌握')
    totals.due += Number(state === '待复习')
    totals.today += p.date === new Date(now.value).toDateString() ? p.today : 0
    totals.hits += p.hits
    totals.attempts += p.attempts
  }
  return totals
})
watch(visible, () => { page.value = 0; reveal.value = '' })
async function load(asWords) {
  loading.value = true
  words.value = asWords
  mode.value = asWords ? '词义判断' : '原文定位'
  filters.value = {}
  reverse.value = false
  detail.value = null
  error.value = ''
  try {
    const [entries, saved] = await Promise.all([expressions(null, asWords), progress.value ?? readProgress()])
    bank.value = catalog(entries)
    progress.value = saved
  } catch {
    error.value = '未能读取本地表达库或学习进度。'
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
  const reversed = mode.value === '四选一' && reverse.value
  round.value = { mode: mode.value, rows: pool.slice(0,count.value), level: level.value,
    reverse: reversed, choicePool: mode.value === '原文定位' ? null : reversed ? reverseChoices.value : forwardChoices.value }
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
    if (detail.value?.row === row) detail.value = {row, stem:'原题暂时无法读取'}
  }
}
onMounted(() => { if (!reports.value) load(words.value) })
</script>

<template>
  <main class="expressions">
    <p v-if="failedChange" role="alert">本次变更尚未保存。<button :disabled="busy" @click="save(failedChange)">重试保存</button>
      <button :disabled="busy" @click="failedChange=null">暂不保存</button>
    </p>
    <p v-if="loading">正在读取表达库…</p>
    <p v-else-if="error" role="alert">{{ error }} <button @click="load(words)">重试</button></p>
    <ExpressionRound v-else-if="round" :round="round" :busy="busy || !!failedChange" @answer="answer" @finish="finish" />
    <p v-else-if="reports && busy" role="status">正在保存训练记录…</p>
    <ExpressionReports v-else-if="reports" :latest="latestReport" @close="closeReports" />
    <template v-else>
      <div class="row">
        <RouterLink to="/?view=more">← 更多</RouterLink>
        <button :disabled="busy || !!failedChange" @click="load(!words)">{{ words ? '同义替换' : '分篇词汇' }}</button>
        <button :disabled="busy || !!failedChange" @click="reports=true">训练记录</button>
      </div>
      <h1>{{ words ? '分篇词汇' : '同义替换' }}</h1>
      <div class="row stats">
        <span>已掌握 <b>{{ stats.mastered }} / {{ concepts.length }}</b></span>
        <span>待复习 <b>{{ stats.due }}</b></span>
        <span>今日训练 <b>{{ stats.today }}</b></span>
        <span>历史正确率 <b>{{ stats.attempts ? Math.round(100*stats.hits/stats.attempts)+'%' : '—' }}</b></span>
      </div>
      <section class="sheet">
        <div class="row">
          <button v-for="m in words ? ['词义判断','限时挑战'] : ['原文定位','四选一','限时挑战']" :key="m" :aria-pressed="mode===m" @click="mode=m">{{ m }}</button>
          <select v-if="mode==='原文定位'" v-model="level" aria-label="定位难度">
            <option>基础</option><option>进阶</option><option>实战</option>
          </select>
          <select v-if="mode==='四选一'" v-model="reverse" aria-label="方向">
            <option :value="false">题干找原文</option><option :value="true">原文找题干</option>
          </select>
          <label>题量 <input type="number" min="1" :max="eligible.length" v-model.number="size" list="sizes"></label>
          <datalist id="sizes"><option value="10"/><option value="20"/><option value="50"/></datalist>
          <button class="primary" :disabled="!count || busy || !!failedChange" @click="start">开始训练 · {{ count }} 题 →</button>
        </div>
        <small>{{ mode==='原文定位' ? '基础提示英文，进阶提示中文，实战只使用本地题库的原文和相邻段落。' : mode==='限时挑战' ? '每题折合 30 秒，共用倒计时。' : '按 A / B / C / D 或点击选项。' }} 连对三次计为掌握，答错即进入待复习。</small>
      </section>
      <h2>表达库 · {{ visible.length }}</h2>
      <div class="row">
        <input v-model="filters.search" type="search" placeholder="搜索英文、中文或篇名">
        <select v-model="mask" aria-label="遮挡"><option value="">双栏对照</option><option value="to">遮挡右栏</option><option value="from">遮挡左栏</option></select>
        <select v-model="filters.source" aria-label="来源" @change="filters.sourceId=undefined"><option :value="undefined">全部来源</option><option v-for="s in options.source" :key="s" :value="s">{{ sources[s] }}</option></select>
        <select v-model="filters.category" aria-label="篇类" @change="filters.sourceId=undefined"><option :value="undefined">全部 Passage</option><option v-for="s in options.category" :key="s">{{ s }}</option></select>
        <select v-model="filters.sourceId" aria-label="篇名"><option :value="undefined">全部篇目与分组</option><option v-for="[key,title] in articles" :key="key" :value="key">{{ title }}</option></select>
        <select v-for="(label,key) in {difficulty:'难度',kind:'类型',frequency:'频率',state:'学习状态'}" :key="key" v-model="filters[key]" :aria-label="label">
          <option :value="undefined">{{ label }}</option>
          <option v-for="s in key==='state' ? ['未学习','学习中','待复习','已掌握','历史错题','收藏'] : key==='frequency' ? ['高频','跨篇重复','解题核心'] : options[key]" :key="s">{{ s }}</option>
        </select>
        <button @click="filters={}">清除筛选</button>
      </div>
      <p v-if="!visible.length">没有匹配的表达。</p>
      <article v-for="r in visible.slice(page*20,page*20+20)" :key="r.occurrence">
        <div v-for="side in ['from','to']" :key="side">
          <button v-if="mask===side && reveal!==r.key" @click="reveal=r.key">揭晓</button>
          <b v-else>{{ r[side] }}</b>
        </div>
        <div>
          <button v-if="r.detail?.passage || (r.source==='reading' && r.id)" class="link" @click="inspect(r)">{{ r.title }}{{ r.id ? ' · ' + r.id : '' }}</button>
          <RouterLink v-else-if="r.source==='writing'" :to="{name:'Result',params:{sessionId:r.sourceId}}">{{ r.title }}</RouterLink>
          <span v-else>{{ sources[r.source] }} · {{ r.title }}</span>
          <small v-if="r.detail?.phonetic && !mask">{{ r.detail.pos }} {{ r.detail.phonetic }} {{ r.detail.extra }}</small>
          <small>{{ r.kind }} · {{ status(progress[r.key],now) }} {{ !mask || reveal===r.key ? r.why : '' }}</small>
        </div>
        <button :disabled="busy || !!failedChange" :aria-pressed="!!progress[r.key]?.star" @click="star(r)">{{ progress[r.key]?.star ? '已收藏' : '收藏' }}</button>
      </article>
      <div class="row" v-if="visible.length">
        <button :disabled="!page" @click="page--">上一页</button>{{ page+1 }} / {{ Math.ceil(visible.length/20) }}
        <button :disabled="(page+1)*20>=visible.length" @click="page++">下一页</button>
      </div>
      <section v-if="detail" class="sheet detail" role="dialog" aria-label="表达出处">
        <button @click="detail=null">关闭</button>
        <h2>{{ detail.row.from }} → {{ detail.row.to }}</h2>
        <p>{{ detail.row.title }}</p>
        <p>{{ detail.stem }}</p><p>{{ detail.passage }}</p><b>{{ detail.row.why }}</b>
        <p>{{ detail.question?.answer }} {{ detail.question?.explanation || detail.explanation }}</p>
        <details v-if="detail.row.detail?.other">
          <summary>另一篇出处 · {{ detail.row.detail.other.title }}</summary>
          <p>{{ detail.row.detail.other.passage }}</p>
          <p>{{ detail.row.detail.other.gist }}</p>
          <p>{{ detail.row.detail.other.logic }}</p>
        </details>
        <RouterLink v-if="detail.row.id" :to="{name:'ReadingRecall',params:{assetId:detail.row.sourceId},query:{question:detail.row.id}}">打开原题 →</RouterLink>
      </section>
    </template>
  </main>
</template>

<style scoped>
.expressions {
  --line:var(--anth-rule,#d9d4cb);
  --blue:var(--accent-cobalt,#294eb5);
  max-width:1160px; margin:auto; padding:32px 24px 80px; line-height:1.6; overflow-wrap:anywhere;
}
h1,h2 { margin:22px 0 12px; }
.expressions :deep(.row) { display:flex; align-items:center; gap:10px; flex-wrap:wrap; margin:12px 0; }
.expressions :deep(.sheet) { background:var(--bg-surface,#fffdf7); border:1px solid var(--line); border-radius:16px; padding:22px; margin:20px 0; }
.expressions :deep(:is(button,input,select)) { max-width:100%; color:inherit; border-radius:9px; padding:8px 12px; background:transparent; border:1px solid var(--line); font:inherit; }
.expressions :deep(button),summary,select { cursor:pointer; }
select { width:auto; max-width:235px !important; }
option { background:var(--bg-surface,#fffdf7); }
input[type=number] { width:90px; }
.expressions :deep(button:disabled) { cursor:default; opacity:.55; }
.expressions :deep(button:hover:not(:disabled)),button[aria-pressed=true] { border-color:var(--blue); color:var(--blue); }
.expressions :deep(button.primary:not(:hover)),.expressions :deep(button.primary:hover:not(:disabled)) { background:var(--blue); color:white; margin-left:auto; }
.stats { justify-content:space-between; }
.stats b { font-size:22px; margin-left:8px; }
article { display:grid; grid-template-columns:1fr 1fr 1.2fr auto; gap:16px; align-items:center; padding:18px 0; border-bottom:1px solid var(--line); }
article b { font-size:18px; }
small { display:block; opacity:.8; }
button.link,a { color:var(--blue); text-align:left; padding:0; border:none; }
.detail.sheet { position:fixed; inset:10% 8%; z-index:100; overflow:auto; box-shadow:0 0 0 100vmax #10172366; }
@media(max-width:700px) { article { grid-template-columns:1fr 1fr; } }
</style>
