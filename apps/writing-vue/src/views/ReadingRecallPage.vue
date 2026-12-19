<script setup>
import { computed, nextTick, onMounted, ref, shallowRef, watch } from 'vue'
import { useRoute } from 'vue-router'
import { getReadingAssetPayload, listReadingAssets } from '@/api/reading-repository.js'
import { getPracticeLibraryProgress, updatePracticeLibraryFlags } from '@/api/practice-library-progress.js'
import { isIdictationReading, isIdictationMaterial } from '@/api/idictation.js'
import { isJiufenAsset } from '@/api/jiufen.js'
import { hasReadingPracticePayload } from '@/modules/practice-reading/readingAssetCore.js'
import { buildRecall } from '@/modules/reading-recall/buildRecall.js'

const route = useRoute()
const id = computed(() => route.params.assetId || '')
const bank = shallowRef([])
const favorites = ref(new Set())
const saving = ref(false)
const favoriteError = ref('')
const search = ref('')
const part = ref('')
const frequency = ref('')
const starred = ref(false)
const frequencies = { high: '高频', medium: '中频', low: '低频' }
const tabs = { questions: '题目速记', language: '语言考点', passage: '阅读原文' }
const tab = ref('questions')
const revealed = ref(new Set())
const focusLine = ref(-1)
const returnId = ref('')
const loading = ref(true)
const error = ref('')
const lesson = shallowRef(null)
const language = shallowRef(null)
const current = computed(() => bank.value.find(asset => asset.id === id.value))
const visible = computed(() => bank.value.filter(asset =>
  (!part.value || asset.category === part.value) &&
  (!frequency.value || asset.frequency === frequency.value) &&
  (!starred.value || favorites.value.has(asset.id)) &&
  (asset.title + ' ' + asset.id).toLowerCase().includes(search.value.trim().toLowerCase())
))
const allOpen = computed(() => revealed.value.size === lesson.value?.questions.length)
const numberOf = key => lesson.value.questions.find(item => item.id === key)?.number
let generation = 0

async function initialize() {
  loading.value = true
  error.value = ''
  try {
    const { items } = await listReadingAssets()
    bank.value = items.filter(asset => hasReadingPracticePayload(asset) && !isJiufenAsset(asset.id)
      && !isIdictationReading(asset.id) && !isIdictationMaterial(asset.id))
    await load()
  } catch {
    error.value = '无法读取本地阅读题库。'
    loading.value = false
  }
  try {
    const rows = await getPracticeLibraryProgress('reading')
    favorites.value = new Set(rows.filter(row => row.isFavorite).map(row => row.assetId))
  } catch {
    favoriteError.value = '收藏记录暂时无法读取。'
  }
}

async function toggleFavorite(key) {
  if (saving.value) return
  saving.value = true
  favoriteError.value = ''
  try {
    const result = await updatePracticeLibraryFlags('reading', key, { isFavorite: !favorites.value.has(key) })
    if (result.isFavorite) favorites.value.add(key)
    else favorites.value.delete(key)
  } catch {
    favoriteError.value = '未能保存收藏，请重试。'
  } finally {
    saving.value = false
  }
}

async function load() {
  const request = ++generation
  lesson.value = language.value = null
  revealed.value.clear()
  tab.value = 'questions'
  focusLine.value = -1
  returnId.value = error.value = ''
  loading.value = !!id.value
  if (!id.value) return
  try {
    if (!current.value) throw new Error()
    const { asset, payload } = await getReadingAssetPayload(id.value)
    if (request !== generation) return
    const data = buildRecall(payload)
    if (!data.questions.length) throw new Error()
    lesson.value = data
    const question = route.query.question
    if (data.questions.some(q => q.id === question)) {
      loading.value = false
      await jump('questions', 'recall-' + question)
      if (request !== generation) return
    }
    const key = id.value
    import('../../../../assets/wordlists/reading-language.json').then(({ default: notes }) => {
      if (request !== generation) return
      const note = notes[key]
      if (note?.sha256 && note.sha256 === asset?.metadata?.sha256) language.value = note
    }).catch(() => { /* Questions still work when optional notes are unavailable. */ })
  } catch {
    if (request === generation) error.value = '这篇材料暂时无法速记，请返回篇目索引重新选择。'
  } finally {
    if (request === generation) loading.value = false
  }
}

function toggle(key) {
  if (revealed.value.has(key)) revealed.value.delete(key)
  else revealed.value.add(key)
}
function toggleAll() {
  revealed.value = new Set(allOpen.value ? [] : lesson.value.questions.map(q => q.id))
}
async function jump(to, target, line = -1, back = '') {
  tab.value = to
  focusLine.value = line
  returnId.value = back
  await nextTick()
  const node = document.getElementById(target)
  node?.scrollIntoView({ block: 'center' })
  node?.focus({ preventScroll: true })
}
watch(id, load)
onMounted(initialize)
</script>

<template>
  <main class="recall" data-reading-recall>
    <RouterLink class="back" :to="id ? '/reading-recall' : '/?view=more'">← {{ id ? '篇目索引' : '更多' }}</RouterLink>
    <p v-if="favoriteError" role="alert">{{ favoriteError }}</p>
    <p v-if="loading" role="status">正在读取本地题库…</p>
    <p v-else-if="error" role="alert">{{ error }} <button class="btn btn-sm" @click="initialize">重试</button></p>
    <template v-else-if="!id">
      <header class="row"><h1>阅读速记</h1><span class="count">{{ visible.length }} / {{ bank.length }} 篇</span></header>
      <div class="row filters">
        <div class="choices">
          <button v-for="key in ['', 'P1', 'P2', 'P3']" :key="key" :aria-pressed="part === key" @click="part = key">{{ key || '全部' }}</button>
        </div>
        <select v-model="frequency" aria-label="出题频率">
          <option value="">全部频率</option>
          <option v-for="(name, key) in frequencies" :key="key" :value="key">{{ name }}</option>
        </select>
        <button class="starred" :aria-pressed="starred" @click="starred = !starred">★ 只看收藏</button>
        <input v-model="search" type="search" placeholder="搜索中英文篇名或编号" aria-label="搜索篇目" />
      </div>
      <ul v-if="visible.length" class="catalog">
        <li v-for="asset in visible" :key="asset.id" class="card row">
          <RouterLink :to="{ name: 'ReadingRecall', params: { assetId: asset.id } }">
            <span class="badge" :class="asset.category">{{ asset.category || '阅读' }}</span>
            <span><b>{{ asset.title }}</b><small>{{ frequencies[asset.frequency] || '本地题库' }} · {{ asset.id }}</small></span>
          </RouterLink>
          <button class="star" :aria-label="'收藏 ' + asset.title" :aria-pressed="favorites.has(asset.id)" :disabled="saving" @click="toggleFavorite(asset.id)">{{ favorites.has(asset.id) ? '★' : '☆' }}</button>
        </li>
      </ul>
      <p v-else>没有符合条件的篇目，请调整筛选条件。</p>
    </template>

    <template v-else-if="lesson">
      <header class="row">
        <h1 class="title">{{ current.title }}</h1>
        <button class="star" aria-label="收藏本篇" :aria-pressed="favorites.has(id)" :disabled="saving" @click="toggleFavorite(id)">{{ favorites.has(id) ? '★' : '☆' }}</button>
        <RouterLink class="btn btn-primary" :to="{name:'PracticeReading', params:{assetId:id}}">开始练习 →</RouterLink>
      </header>
      <nav class="row tabs" aria-label="速记内容">
        <div class="choices">
          <button v-for="(name, key) in tabs" :key="key" :aria-pressed="tab === key" @click="jump(key, 'recall-body')">{{ name }}</button>
        </div>
        <template v-if="tab === 'questions'">
          <span class="count">已揭晓 {{ revealed.size }} / {{ lesson.questions.length }}</span>
          <button class="link" @click="toggleAll">{{ allOpen ? '收起全部' : '展开全部答案' }}</button>
        </template>
        <button v-if="returnId" class="link" @click="jump('questions', 'recall-' + returnId)">↩ 返回第 {{ numberOf(returnId) }} 题</button>
      </nav>
      <div id="recall-body">
        <div v-if="tab === 'questions'" class="spread">
          <aside>
            <button v-for="group in lesson.groups" :key="group.id" @click="jump('questions', 'group-' + group.id)">
              {{ group.title }} <small>Q{{ group.items[0].number }} – {{ group.items.at(-1).number }}</small>
            </button>
          </aside>
          <div>
            <section v-for="group in lesson.groups" :id="'group-' + group.id" :key="group.id">
              <h2>{{ group.title }}</h2>
              <article v-for="prompt in group.prompts" :key="prompt.questions[0].id" class="card">
                <details v-if="prompt.instructions && prompt.instructions !== prompt.stem" class="guide">
                  <summary>题组说明</summary>{{ prompt.instructions }}
                </details>
                <p class="stem" lang="en">{{ prompt.stem }}</p>
                <img v-for="image in prompt.images" :key="image.src" :src="image.src" :alt="image.alt || '题目配图'" />
                <ul v-if="prompt.options?.length && !group.title.includes('判断')" class="options">
                  <li v-for="(option, i) in prompt.options" :key="i"><b>{{ option.label }}</b> {{ option.text }}</li>
                </ul>
                <div v-for="q in prompt.questions" :key="q.id" class="question">
                  <p v-if="q.translation" class="translation">{{ q.translation }}</p>
                  <button :id="'recall-' + q.id" class="reveal row" :aria-expanded="revealed.has(q.id)" @click="toggle(q.id)">
                    <b>Q{{ q.number }}</b>
                    <span>{{ revealed.has(q.id) ? '收起答案 −' : '揭晓答案 +' }}</span>
                  </button>
                  <div v-if="revealed.has(q.id)" class="answer">
                    <strong>{{ q.answer || '暂无标准答案' }}</strong>
                    <p v-if="q.explanation">{{ q.explanation }}</p>
                    <button class="link" @click="jump('passage', q.evidence < 0 ? 'recall-body' : 'line-' + q.evidence, q.evidence, q.id)">
                      {{ q.evidence < 0 ? '查看原文' : '查看解析引用的段落' }} →
                    </button>
                  </div>
                </div>
              </article>
            </section>
          </div>
        </div>
        <div v-else-if="tab === 'passage'" class="card passage">
          <p v-for="(line,i) in lesson.passage" :id="'line-' + i" :key="i" :class="{highlight:focusLine === i}" lang="en">{{ line }}</p>
          <p v-if="!lesson.passage.length">暂无可用原文。</p>
        </div>
        <div v-else-if="language" class="language">
          <section v-if="language.words.length" class="card">
            <h2>本篇精选词汇</h2>
            <dl><div v-for="word in language.words" :key="word.term"><dt>{{ word.term }}</dt><dd>{{ word.meaning }}</dd></div></dl>
          </section>
          <section v-if="language.pairs.length" class="card">
            <h2>同义替换</h2>
            <article v-for="(pair,i) in language.pairs" :key="i">
              <button class="link" @click="jump('questions','recall-' + pair.id)">Q{{ numberOf(pair.id) }} ↗</button>
              <b>{{ pair.from }} → {{ pair.to }}</b><p>{{ pair.why }}</p>
            </article>
          </section>
          <section v-if="language.points.length" class="card">
            <h2>高频考点</h2>
            <article v-for="(point,i) in language.points" :key="i">
              <button v-if="numberOf(point.id)" class="link" @click="jump('questions','recall-' + point.id)">Q{{ numberOf(point.id) }} ↗</button>
              <b>{{ point.title }}</b><p>{{ point.text }}</p>
            </article>
          </section>
          <section v-if="language.sentences.length" class="card sentences">
            <h2>长难句拆解</h2>
            <article v-for="sentence in language.sentences" :key="sentence.text">
              <p class="stem" lang="en">{{ sentence.text }}</p>
              <b>主干</b> {{ sentence.skeleton }}<p>{{ sentence.gist }}</p>
            </article>
          </section>
        </div>
        <p v-else>此版本暂未收录语言考点，可以先查看题目解析和原文。</p>
      </div>
    </template>
  </main>
</template>

<style scoped>
.recall {
  --rule: var(--anth-rule, #d9d4cb);
  --paper: var(--bg-surface, #fffdf7);
  --muted: var(--anth-ink-muted, #6f6a62);
  --blue: var(--accent-cobalt, #294eb5);
  max-width: 1160px;
  margin: 0 auto;
  padding: 32px 24px 80px;
  line-height: 1.65;
  overflow-wrap: anywhere;
}
.row, .catalog a, .choices { display:flex; align-items:center; gap:14px; }
.row { flex-wrap:wrap; }
a { text-decoration:none; color:inherit; }
.back, .link, .star, aside button, .choices button, .starred, .reveal {
  cursor:pointer; color:inherit; border:0; background:none; font:inherit; padding:0;
}
.back, small, .count, .guide, .translation, dd { color:var(--muted); }
small { display:block; font-size:13px; margin-top:4px; }
.back:hover, .link, .catalog a:hover, aside button:hover, .reveal span, .language dt { color:var(--blue); }
header { margin:16px 0 24px; }
h1,h2,p,dl,dd { margin:0; }
h1 { font-size:clamp(32px,4vw,46px); line-height:1.2; letter-spacing:-.035em; }
.title { font-size:clamp(24px,3vw,34px); flex:1; }
h2 { font-size:21px; margin-bottom:14px; }
.count { font-variant-numeric:tabular-nums; font-size:14px; }
.filters, .tabs { padding-bottom:18px; margin-bottom:20px; border-bottom:1px solid var(--rule); }
.choices, input, select, .starred { border-radius:24px; border:1px solid currentColor; }
.choices { gap:2px; padding:3px; }
.choices button { padding:5px 16px; border-radius:20px; font-weight:600; }
.choices [aria-pressed=true], .starred[aria-pressed=true] { background:var(--anth-ink,#241f1a); color:var(--paper); }
.starred, input, select { padding:8px 15px; color:inherit; font:inherit; background:var(--paper); }
input { min-width:0; margin-left:auto; width:min(100%,300px); }
.catalog, .language { display:grid; grid-template-columns:repeat(2,minmax(0,1fr)); gap:14px; margin:0; padding:0; }
.catalog li { padding:0 18px; gap:6px; }
.catalog a { flex:1; padding:18px 0; min-height:100px; }
.badge { background:#ffd35d; color:#221d16; font-weight:800; padding:9px 12px; border-radius:12px; }
.P2 { background:#a8c7ff; }
.P3 { background:#92d4a7; }
.star { padding:4px; font-size:24px; }
.star[aria-pressed=true] { color:var(--accent-vermilion,#bd4429); }
.tabs { position:sticky; top:var(--shell-header-height,56px); z-index:3; background:var(--bg-canvas,#eee9df); padding:10px 0; }
.tabs .choices { margin-right:auto; }
.spread { display:grid; grid-template-columns:210px minmax(0,1fr); gap:30px; }
aside { position:sticky; top:150px; align-self:start; display:grid; }
aside button { text-align:left; padding:12px 0; font-weight:700; border-bottom:1px solid var(--rule); }
#recall-body, .spread section { scroll-margin-top:150px; }
.spread section + section { margin-top:34px; }
.spread article, .language section { padding:22px 24px; }
.spread article + article { margin-top:14px; }
.guide, .answer p { white-space:pre-line; font-size:15px; }
summary { cursor:pointer; width:fit-content; margin-bottom:10px; }
.stem, .passage { font: 19px/1.7 Georgia, serif; }
img { display:block; max-width:100%; margin:16px auto; }
.options { list-style:none; padding:0; }
.options b, .language .link { margin-right:10px; }
.translation { margin-top:10px; }
.reveal { width:100%; justify-content:space-between; border-top:1px solid var(--rule); padding-top:13px; margin-top:16px; }
.reveal span, .link { font-size:14px; font-weight:600; }
.answer { padding-top:14px; display:grid; gap:10px; justify-items:start; }
.answer strong { font-size:20px; background:var(--anth-warning-soft); color:var(--anth-ink); border-radius:6px; padding:0 8px; }
.passage { max-width:820px; margin:auto; padding:clamp(20px,4vw,54px); }
.passage p + p, .language p { margin-top:10px; }
.highlight { background:var(--anth-warning-soft); color:var(--anth-ink); border-radius:6px; }
.language article + article, dl div + div { border-top:1px solid var(--rule); margin-top:12px; padding-top:12px; }
dl div { display:grid; grid-template-columns: 35% 1fr; gap:12px; }
dt { font-weight:700; }
.sentences { grid-column:1/-1; }
.sentences .stem { margin-bottom:10px; }
@media(max-width:820px) {
  .catalog, .language, .spread { grid-template-columns:minmax(0,1fr); }
  .recall { padding:20px 12px 60px; }
  .choices button { padding:6px 10px; }
  .tabs, aside { position:static; }
  aside { display:flex; flex-wrap:wrap; gap:14px; }
  .filters input { width:100%; }
}
</style>
