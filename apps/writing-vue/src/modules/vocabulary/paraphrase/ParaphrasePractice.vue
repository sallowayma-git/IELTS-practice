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
import ExpressionSource from './ExpressionSource.vue'

const props = defineProps({ locked: Boolean, active: { type: Boolean, default: true } })
const emit = defineEmits(['save', 'finish'])
const route = useRoute()
const words = ref(route.query.library === 'words')
const bank = shallowRef([])
const modes = computed(() => words.value ? ['meaning', 'timed'] : ['locate', 'choice', 'timed'])
const mode = ref(modes.value[0])
const level = ref('basic')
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
const scopeOpen = ref(false)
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
// What the closed practice-range summary names; an empty list means everything.
const activeFilters = computed(() => {
  const f = filters.value
  return [
    f.source && expressionLabel('source', f.source),
    f.category,
    f.sourceId && bank.value.find(r => r.sourceId === f.sourceId)?.title,
    ...Object.keys(filterLabels).map(key => f[key] && expressionLabel(key, f[key])),
    f.search?.trim() && `“${f.search.trim()}”`
  ].filter(Boolean)
})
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
let loads = 0
async function load(asWords) {
  const mine = ++loads
  loading.value = true
  words.value = asWords
  mode.value = modes.value[0]
  filters.value = {}
  reverse.value = false
  detail.value = null
  error.value = ''
  try {
    const [entries, saved] = await Promise.all([expressions(null, asWords), progress.value ?? readProgress()])
    if (mine !== loads) return
    bank.value = catalog(entries)
    progress.value = saved
  } catch {
    if (mine === loads) error.value = 'expressions.cannot-load'
  } finally {
    if (mine === loads) loading.value = false
  }
}
function chooseLibrary(asWords) {
  if (asWords === words.value) return
  if (started) void load(asWords)
  else words.value = asWords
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
  if (wordsRequested) {
    wordsRequested = false
    chooseLibrary(true)
  }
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
watch(() => props.active, active => { if (!active) detail.value = null })
// The word list's link may arrive while this screen is kept; a round in progress finishes first.
let wordsRequested = false
watch(() => route.query.library, library => {
  if (library !== 'words') return
  if (round.value) wordsRequested = true
  else chooseLibrary(true)
})
defineExpose({ inRound: computed(() => Boolean(round.value)) })
</script>

<template>
  <div class="pp">
    <p v-if="loading" class="section-meta" role="status">{{ t('expressions.loading') }}</p>
    <div v-else-if="error" class="inline-message inline-message-error pp__row-wrap" role="alert">
      <span>{{ t(error) }}</span>
      <button class="btn btn-secondary btn-sm" type="button" @click="load(words)">{{ t('common.retry') }}</button>
    </div>
    <ExpressionRound v-else-if="round" :round="round" :busy="locked" :active="active" @answer="answer" @finish="finish" />
    <template v-else>
      <section class="card pp__setup">
        <div class="field">
          <span id="pp-what" class="field-label">{{ t('expressions.what') }}</span>
          <div class="segmented" role="group" aria-labelledby="pp-what">
            <button v-for="asWords in [false, true]" :key="String(asWords)" class="segmented-item" type="button"
              :aria-pressed="words === asWords" :disabled="locked" @click="chooseLibrary(asWords)">
              {{ t(asWords ? 'expressions.words' : 'expressions.pairs') }}
            </button>
          </div>
        </div>
        <div class="field">
          <span id="pp-how" class="field-label">{{ t('expressions.how') }}</span>
          <div class="pp__row-wrap">
            <div class="segmented" role="group" aria-labelledby="pp-how">
              <button v-for="m in modes" :key="m" class="segmented-item" type="button" :aria-pressed="mode === m"
                @click="mode = m">{{ expressionLabel('mode', m) }}</button>
            </div>
            <select v-if="mode === 'locate'" v-model="level" class="select pp__auto" :aria-label="t('expressions.locate-difficulty')">
              <option v-for="id in ['basic', 'advanced', 'exam']" :key="id" :value="id">{{ expressionLabel('difficulty', id) }}</option>
            </select>
            <select v-if="mode === 'choice'" v-model="reverse" class="select pp__auto" :aria-label="t('expressions.direction')">
              <option :value="false">{{ t('expressions.forward') }}</option>
              <option :value="true">{{ t('expressions.reverse') }}</option>
            </select>
          </div>
          <span class="field-help">{{ expressionLabel('hint', mode) }}</span>
        </div>

        <details class="pp__scope" :open="scopeOpen" @toggle="scopeOpen = $event.target.open">
          <summary>
            <strong>{{ t('expressions.scope') }}</strong>
            <span class="section-meta">{{ activeFilters.length
              ? t('expressions.scope-filtered', { names: activeFilters.join(' · '), count: eligible.length })
              : t('expressions.scope-all', { count: eligible.length }) }}</span>
          </summary>
          <p class="section-meta">{{ t('expressions.scope-note') }}</p>
          <div class="pp__filters">
            <input v-model="filters.search" class="input pp__search" type="search" :placeholder="t('expressions.search')" :aria-label="t('expressions.search')">
            <select v-model="filters.source" class="select" :aria-label="t('expressions.source')" @change="filters.sourceId = undefined">
              <option :value="undefined">{{ t('expressions.all-sources') }}</option>
              <option v-for="s in options.source" :key="s" :value="s">{{ expressionLabel('source', s) }}</option>
            </select>
            <select v-model="filters.category" class="select" :aria-label="t('expressions.category')" @change="filters.sourceId = undefined">
              <option :value="undefined">{{ t('expressions.all-categories') }}</option>
              <option v-for="s in options.category" :key="s" :value="s">{{ s }}</option>
            </select>
            <select v-model="filters.sourceId" class="select" :aria-label="t('expressions.title')">
              <option :value="undefined">{{ t('expressions.all-titles') }}</option>
              <option v-for="[key, title] in articles" :key="key" :value="key">{{ title }}</option>
            </select>
            <select v-for="(label, key) in filterLabels" :key="key" v-model="filters[key]" class="select" :aria-label="t(label)">
              <option :value="undefined">{{ t(label) }}</option>
              <option v-for="s in options[key]" :key="s" :value="s">{{ expressionLabel(key, s) }}</option>
            </select>
          </div>
          <button class="btn btn-ghost btn-sm" type="button" :disabled="!activeFilters.length" @click="filters = {}">{{ t('expressions.clear-filters') }}</button>
        </details>
        <button v-if="!scopeOpen && activeFilters.length" class="btn btn-ghost btn-sm pp__start-item" type="button"
          @click="filters = {}">{{ t('expressions.clear-filters') }}</button>

        <div class="pp__row-wrap">
          <label class="pp__row-wrap">{{ t('expressions.size') }}
            <input v-model.number="size" class="input pp__size" type="number" min="1" :max="eligible.length" list="sizes">
          </label>
          <datalist id="sizes"><option value="10"/><option value="20"/><option value="50"/></datalist>
          <button class="btn btn-primary" type="button" :disabled="!count || locked" @click="start">{{ t('expressions.start', { count }) }}</button>
        </div>
      </section>

      <div class="pp__stats">
        <div class="stat">
          <span class="stat-label">{{ t('expressions.state.mastered') }}</span>
          <span class="stat-value">{{ stats.mastered }} / {{ concepts.length }}</span>
        </div>
        <div class="stat">
          <span class="stat-label">{{ t('expressions.state.due') }}</span>
          <span class="stat-value">{{ stats.due }}</span>
        </div>
        <div class="stat">
          <span class="stat-label">{{ t('expressions.today') }}</span>
          <span class="stat-value">{{ stats.today }}</span>
        </div>
        <div class="stat">
          <span class="stat-label">{{ t('expressions.accuracy') }}</span>
          <span class="stat-value">{{ stats.attempts ? Math.round(100 * stats.hits / stats.attempts) + '%' : '—' }}</span>
        </div>
      </div>
      <p class="section-meta">{{ t('expressions.mastery') }}</p>

      <div class="pp__library-head">
        <h2>{{ t('expressions.library') }} · {{ visible.length }}</h2>
        <select v-model="mask" class="select pp__auto" :aria-label="t('expressions.mask')">
          <option value="">{{ t('expressions.show-both') }}</option>
          <option value="to">{{ t('expressions.hide-right') }}</option>
          <option value="from">{{ t('expressions.hide-left') }}</option>
        </select>
      </div>
      <p class="section-meta">{{ t('expressions.library-note') }}</p>
      <div v-if="!visible.length" class="empty-state">
        <p class="empty-state-desc">{{ t('expressions.no-match') }}</p>
      </div>
      <div v-else class="list">
        <div v-for="r in visible.slice(page * 20, page * 20 + 20)" :key="r.occurrence" class="list-row pp__entry">
          <div v-for="side in ['from', 'to']" :key="side">
            <button v-if="mask === side && reveal !== r.key" class="btn btn-secondary btn-sm" type="button" @click="reveal = r.key">{{ t('expressions.reveal') }}</button>
            <b v-else class="pp__term">{{ r[side] }}</b>
          </div>
          <div>
            <button v-if="r.detail?.passage || (r.source === 'reading' && r.id)" class="btn btn-link pp__source" type="button" @click="inspect(r)">{{ expressionTitle(r) }}{{ r.id ? ' · ' + r.id : '' }}</button>
            <RouterLink v-else-if="r.source === 'writing'" class="btn btn-link pp__source" :to="{ name: 'Result', params: { sessionId: r.sourceId } }">{{ expressionTitle(r) }}</RouterLink>
            <span v-else>{{ expressionLabel('source', r.source) }} · {{ expressionTitle(r) }}</span>
            <small v-if="r.detail?.phonetic && !mask">{{ r.detail.pos }} {{ r.detail.phonetic }} {{ r.detail.extra }}</small>
            <small>{{ expressionLabel('kind', r.kind) }} · {{ expressionLabel('state', status(progress[r.key], now)) }} {{ !mask || reveal === r.key ? r.why : '' }}</small>
          </div>
          <button class="btn btn-secondary btn-sm pp__star" type="button" :disabled="locked" :aria-pressed="!!progress[r.key]?.star" @click="star(r)">{{ t(progress[r.key]?.star ? 'expressions.favourited' : 'expressions.state.favourite') }}</button>
        </div>
      </div>
      <div v-if="visible.length" class="pp__row-wrap">
        <button class="btn btn-secondary btn-sm" type="button" :disabled="!page" @click="page--">{{ t('expressions.previous') }}</button>
        <span class="section-meta">{{ page + 1 }} / {{ Math.ceil(visible.length / 20) }}</span>
        <button class="btn btn-secondary btn-sm" type="button" :disabled="(page + 1) * 20 >= visible.length" @click="page++">{{ t('expressions.next') }}</button>
      </div>
      <ExpressionSource v-if="detail" :detail="detail" @close="detail = null" />
    </template>
  </div>
</template>

<style scoped>
.pp { display: grid; grid-template-columns: minmax(0, 1fr); gap: var(--anth-space-4); min-width: 0; }
.pp h2, .pp p { margin: 0; }
.pp__setup { display: grid; grid-template-columns: minmax(0, 1fr); gap: var(--anth-space-4); }
.pp__setup .segmented { flex-wrap: wrap; align-self: flex-start; }
.pp__setup .segmented-item { height: auto; min-height: 30px; white-space: normal; }
.pp__row-wrap { display: flex; flex-wrap: wrap; align-items: center; gap: var(--anth-space-2); }
.pp .pp__auto { width: auto; max-width: 100%; }
.pp .pp__size { width: 6rem; }
.pp__scope { min-width: 0; padding-block: var(--anth-space-3); border-block: 1px solid var(--anth-rule); }
.pp__scope summary { min-height: 28px; cursor: pointer; }
.pp__scope summary strong { margin-inline-end: var(--anth-space-2); }
.pp__filters { display: grid; grid-template-columns: repeat(auto-fill, minmax(min(100%, 11rem), 1fr)); gap: var(--anth-space-2); margin-block: var(--anth-space-3); }
.pp__search { grid-column: 1 / -1; }
.pp__start-item { justify-self: start; }
.pp__stats { display: grid; grid-template-columns: repeat(4, minmax(0, 1fr)); gap: var(--anth-space-3) 0; }
.pp__library-head { display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: var(--anth-space-2); }
.pp .list .pp__entry { grid-template-columns: minmax(0, 1fr) minmax(0, 1fr) minmax(0, 1.2fr) auto; }
.pp__term { font-size: 18px; }
.pp__entry small { display: block; color: var(--anth-ink-muted); }
.pp .pp__source { justify-content: flex-start; text-align: left; }
.pp .pp__star[aria-pressed="true"] { border-color: var(--anth-accent); color: var(--anth-accent-ink); }
@media (max-width: 640px) {
  .pp__scope summary { min-height: var(--anth-touch-target); }
  .pp__stats { grid-template-columns: repeat(2, minmax(0, 1fr)); }
  .pp__stats .stat:nth-child(odd) { padding-left: 0; border-left: 0; }
  .pp .list .pp__entry { grid-template-columns: minmax(0, 1fr) minmax(0, 1fr); }
}
@media (pointer: coarse) {
  .pp__scope summary { min-height: var(--anth-touch-target); }
}
</style>
