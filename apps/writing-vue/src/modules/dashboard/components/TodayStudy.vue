<template>
  <section class="card study" data-today-study>
    <header class="panel-header">
      <h3 class="study-title"><span class="study-dot" aria-hidden="true"></span>{{ archive ? '学习打卡' : '今日学习' }} <span class="study-count t-num">{{ completed }} / {{ tasks.length }}</span></h3>
      <input v-if="archive" type="date" aria-label="查看学习日" :value="day" :max="today" :disabled="busy" @change="changeDay" />
      <button v-else class="btn btn-secondary btn-sm" :disabled="busy" @click="edit()">＋ 添加任务</button>
    </header>
    <div class="meter" aria-hidden="true"><span :style="{ width: (completed / (tasks.length || 1) * 100) + '%' }"></span></div>
    <p v-if="error" role="alert">{{ error }} <button class="btn btn-ghost btn-sm" @click="load">重试</button></p>
    <div v-if="tasks.length" class="tasks">
      <div v-for="item in ordered" :key="item.id" class="task" :class="{ done: item.done }" :data-study-id="item.id">
        <input type="checkbox" :checked="item.done" :disabled="archive || busy || !!item.result"
          :aria-label="'打卡 ' + item.title" @click.prevent="run({kind:'check',id:item.id,done:!item.done})" />
        <button class="subject" :disabled="archive || busy || item.done || item.activity === 'manual'" @click="launch(item)">
          <span class="line"><b>{{ item.title }}</b><small>{{ names[item.activity] }} · {{ item.minutes }} 分钟</small></span>
          <span v-if="item.why" class="reason">{{ item.why }}</span>
          <span v-if="item.done" class="receipt">{{ receipt(item) }}</span>
        </button>
        <button v-if="!archive" class="edit" :aria-label="'编辑 ' + item.title" :disabled="busy" @click="edit(item)">•••</button>
      </div>
    </div>
    <p v-else-if="!error" class="empty">{{ busy ? '读取中…' : archive ? '这一天没有学习任务。' : '还没有任务。先添加一项练习，有足够的练习记录后，这里会出现针对性建议。' }}</p>
    <footer v-if="!archive">
      <span>{{ remaining ? '预计还需 ' + remaining + ' 分钟' : tasks.length ? '今天的任务已完成' : '按自己的节奏开始' }}</span>
      <RouterLink to="/history?study=1">查看打卡记录 →</RouterLink>
    </footer>
    <dialog ref="editor" class="atlas-paper" aria-labelledby="study-edit-title">
      <form @submit.prevent="save">
        <h3 id="study-edit-title">{{ draft.id ? '编辑任务' : '添加任务' }}</h3>
        <label>任务名称<input v-model.trim="draft.title" maxlength="80" required placeholder="例如，练习一篇阅读" autofocus /></label>
        <label>完成方式<select v-model="draft.activity"><option v-for="(name,id) in names" :key="id" :value="id">{{ name }}</option></select></label>
        <label>预计分钟<input type="number" v-model.number="draft.minutes" min="1" max="180" required /></label>
        <small>{{ draft.activity === 'manual' ? '完成后手动打卡。' : '提交对应练习后自动打卡，也可以手动完成。' }}</small>
        <p v-if="error" role="alert">{{ error }}</p>
        <div class="actions">
          <button v-if="draft.id" type="button" class="btn btn-ghost btn-sm remove" :disabled="busy" @click="remove">{{ confirming ? '确认删除' : '删除' }}</button>
          <button type="button" class="btn btn-secondary btn-sm" @click="editor.close()">取消</button>
          <button class="btn btn-primary btn-sm" :disabled="busy || !draft.title">保存</button>
        </div>
      </form>
    </dialog>
  </section>
</template>

<script setup>
import { computed, onMounted, onUnmounted, ref } from 'vue'
import { useRouter } from 'vue-router'
import { invokeCommand, unwrapCommandResponse } from '@/api/tauri-bridge.js'
import { weeklyTarget } from '@/modules/notebook/weekly.js'

const props = defineProps({ archive: Boolean })
const router = useRouter()
const names = { reading: '阅读', listening: '听力', writing: '写作', dictation: '单词听写', manual: '手动打卡' }
const localDay = () => {
  const d = new Date()
  return new Date(d.getTime() - d.getTimezoneOffset() * 60000).toISOString().slice(0,10)
}
const today = ref(localDay())
const day = ref(today.value)
const tasks = ref([])
const busy = ref(false)
const error = ref('')
const editor = ref(null)
const draft = ref({})
const confirming = ref(false)
const ordered = computed(() => [...tasks.value].sort((a,b) => Number(a.done) - Number(b.done)))
const completed = computed(() => tasks.value.filter(t => t.done).length)
const remaining = computed(() => tasks.value.reduce((n,t) => n + (t.done ? 0 : t.minutes),0))

function receipt(item) {
  if (item.manual) return '手动完成'
  const { correct, total, band } = item.result
  if (item.activity === 'writing') return band == null ? '已提交 · 暂无评分' : '已提交 · Band ' + band
  return total ? '自动完成 · 答对 ' + correct + ' / ' + total : '已提交'
}

async function run(action) {
  if (busy.value) return
  busy.value = true
  error.value = ''
  try {
    const data = unwrapCommandResponse(await invokeCommand('study_plan_day', { day: day.value, action }), 'study_plan_day')
    if (action.kind === 'launch') return data
    tasks.value = data
    return true
  } catch {
    error.value = '无法更新任务，请重试。'
  } finally {
    busy.value = false
  }
}
function load() { return run({ kind: props.archive ? 'read' : 'today' }) }
function changeDay(event) {
  if (!event.target.value || event.target.value > today.value) return
  day.value = event.target.value
  tasks.value = []
  void load()
}
function edit(item) {
  draft.value = item ? { id:item.id, title:item.title, activity:item.activity, minutes:item.minutes } :
    { title:'', activity:'reading', minutes:15 }
  confirming.value = false
  editor.value.showModal()
}
async function save() {
  if (await run({ kind:draft.value.id ? 'edit' : 'add', ...draft.value })) editor.value.close()
}
async function remove() {
  if (!confirming.value) { confirming.value = true; return }
  if (await run({ kind:'remove', id:draft.value.id })) editor.value.close()
}
async function launch(item) {
  if (item.activity === 'writing') return router.push({ name:'Compose' })
  if (item.activity === 'dictation') return router.push({ name:'Vocabulary', query:{mode:'dictation'} })
  const assetId = await run({kind:'launch', id:item.id})
  if (error.value) return
  if (assetId) return router.push({name:item.activity === 'reading' ? 'PracticeReading' : 'PracticeListening',params:{assetId}})
  if (item.activity === 'listening') return router.push({name:'ListeningLibrary'})
  return router.push(item.why ? weeklyTarget({type:'kind',key:item.skill}) : {path:'/',query:{view:'browse'}})
}
let timer
function refresh() {
  if (busy.value || editor.value?.open) return
  const current = localDay()
  if (today.value !== current) {
    if (day.value === today.value) day.value = current
    today.value = current
    void load()
  }
}
onMounted(() => {
  void load()
  timer = setInterval(refresh, 30000)
  window.addEventListener('focus', refresh)
})
onUnmounted(() => {
  clearInterval(timer)
  window.removeEventListener('focus', refresh)
})
</script>

<style scoped>
.study { min-width:0; display:flex; flex-direction:column; gap:12px; }
.study .panel-header,.study h3,.study p { margin:0; }
.study h3 { font-family:var(--anth-font-sans); font-size:20px; font-weight:800; letter-spacing:-0.02em; }
.study-title { display:inline-flex; align-items:center; gap:9px; }
.study-dot { width:11px; height:11px; border:1.5px solid var(--border-ink); border-radius:50%; background:var(--accent-mustard); flex:none; }
.study-count { display:inline-flex; align-items:center; padding:2px 9px; border:1.5px solid var(--border-ink); border-radius:999px; background:var(--wash-mustard); color:var(--ink-primary); font-size:12px; font-weight:800; line-height:1.3; }
.study small,.reason,footer,.empty { color:var(--anth-ink-muted); font-size:13px; font-weight:500; }
.empty { margin:4px 0; padding:18px 16px; border:1.5px dashed var(--anth-field-border); border-radius:14px; background:var(--wash-stone); line-height:1.65; }
.meter { background:var(--bg-surface-muted,#e7e3dc); border:1.5px solid var(--border-ink); border-radius:999px; height:10px; overflow:hidden; }
.meter span { display:block; height:100%; background:var(--accent-cobalt); border-radius:999px; }
.tasks { max-height:286px; overflow:auto; overscroll-behavior:contain; }
.task { display:flex; gap:12px; align-items:center; padding:13px 0; }
.task + .task { border-top:1px solid var(--anth-border,#d9d4cb); }
.task input { width:19px; height:19px; accent-color:var(--accent-cobalt); flex:none; }
.subject,.edit { background:none; color:inherit; border:0; cursor:pointer; padding:3px; font:inherit; }
.subject { text-align:left; flex:1; display:grid; gap:5px; overflow-wrap:anywhere; }
.line,footer,.actions { display:flex; gap:8px; flex-wrap:wrap; align-items:center; justify-content:space-between; }
.subject:enabled:hover b,footer a,.receipt { color:var(--accent-cobalt); }
.done b { text-decoration:line-through; color:var(--anth-ink-muted); }
.subject:disabled { cursor:default; }
.receipt { font-size:13px; }
.edit { letter-spacing:2px; min-height:32px; }
footer { margin-top:auto; }
.study dialog { width:min(420px,90vw); border:2px solid var(--border-ink); border-radius:var(--radius-window, 18px); box-shadow:var(--shadow-md); color:inherit; background:var(--bg-surface-raised); padding:24px; }
.study dialog::backdrop { background:#15151555; }
form,label { display:grid; gap:8px; }
form { gap:16px; }
label input,select,input[type=date] { font:inherit; color:inherit; background:var(--bg-surface); border:1px solid var(--border-ink); border-radius:8px; padding:8px; min-width:0; }
.actions { justify-content:flex-end; }
.actions .remove { margin-right:auto; color:var(--accent-vermilion); }
</style>
