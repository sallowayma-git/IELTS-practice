<script setup>
import { computed, onMounted, ref, shallowRef, watch } from 'vue'
import { useRoute } from 'vue-router'
import { expressions, readProgress } from '@/api/expressions.js'
import { t } from '@/i18n/index.js'
import { expressionLabel, expressionTitle } from './labels.js'
import { getReadingAssetPayload } from '@/api/reading-repository.js'
import { buildRecall } from '@/modules/reading-recall/buildRecall.js'
import { bundledContext, catalog, choicePool, record, status, contextFor } from './expressions.js'
import { shuffled } from '../shuffle.js'
import ExpressionRound from './ExpressionRound.vue'

const props = defineProps({ locked: Boolean, active: { type: Boolean, default: true } })
const emit = defineEmits(['save', 'finish'])
const route = useRoute()
const words = ref(route.query.library === 'words')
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
const loading = ref(true)
const error = ref('')
const progress = ref(null)
const now = ref(Date.now())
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
function star(row) {
  const p = progress.value[row.key]
  progress.value[row.key] = { ...p, star: !p?.star }
  emit('save', {identity:row.key, state:progress.value[row.key]})
}
function answer(row, correct) {
  now.value = Date.now()
  progress.value[row.key] = record(progress.value[row.key], correct, now.value)
  emit('save', {identity:row.key, state:progress.value[row.key]})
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
  if (report.results.length) emit('finish', { ...report, words: words.value })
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
// The records tab opened first does not need the practice bank; load it when
// the practice tab is first shown.
let started = false
function ensureLoaded() {
  if (started || !props.active) return
  started = true
  void load(words.value)
}
onMounted(ensureLoaded)
watch(() => props.active, ensureLoaded)
</script>

<template>
  <div>
    <p v-if="loading" role="status">{{ t('expressions.loading') }}</p>
    <p v-else-if="error" role="alert">{{ t(error) }} <button @click="load(words)">{{ t('common.retry') }}</button></p>
    <ExpressionRound v-else-if="round" :round="round" :busy="locked" :active="active" @answer="answer" @finish="finish" />
    <template v-else>
      <div class="row">
        <button :disabled="locked" @click="load(!words)">{{ t(words ? 'expressions.pairs' : 'expressions.words') }}</button>
      </div>
      <h2>{{ t(words ? 'expressions.words' : 'expressions.pairs') }}</h2>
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
          <button class="primary" :disabled="!count || locked" @click="start">{{ t('expressions.start', { count }) }}</button>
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
        <button :disabled="locked" :aria-pressed="!!progress[r.key]?.star" @click="star(r)">{{ t(progress[r.key]?.star ? 'expressions.favourited' : 'expressions.state.favourite') }}</button>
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
  </div>
</template>

