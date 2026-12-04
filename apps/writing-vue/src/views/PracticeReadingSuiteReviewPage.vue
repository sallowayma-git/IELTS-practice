<template>
  <section class="suite-review" data-suite-review-workspace>
    <header class="suite-review-header">
      <div><h1>整套复盘</h1><p v-if="suite"><template v-if="suite.status==='completed'">{{ modeLabel }} · {{ suite.aggregate.correct }}/{{ suite.aggregate.totalQuestions }} · {{ suite.aggregate.percentage }}% · {{ duration(suite.aggregate.duration) }}</template><template v-else>{{ modeLabel }} · {{ suite.status==='active' ? '进行中' : '记录未完成' }} · {{ suite.aggregate.submittedPassages }}/3 已提交，可回顾已交篇</template></p></div>
      <div class="suite-review-actions"><router-link :to="{name:'PracticeReadingSuite',params:{sessionId}}">整套概览</router-link><HistoryExitLink>练习记录</HistoryExitLink>
        <router-link v-if="continueEntry" data-suite-review-continue :to="{name:'PracticeReading',params:{assetId:continueEntry.assetId},query:{suiteSessionId:sessionId}}">继续当前篇</router-link>
        <select v-model="redoMode" aria-label="重做练习模式"><option value="simulation">模拟机考</option><option value="classic">经典练习</option><option value="stationary">驻足回顾</option></select>
        <button class="btn btn-primary" :disabled="restarting || suite?.status !== 'completed'" data-suite-redo @click="restart">{{ restarting?'正在创建…':'重做这套题' }}</button></div>
    </header>
    <p v-if="error" role="alert">{{ error }} <button class="btn-text" @click="load">重试</button></p>
    <p v-if="loading" role="status">正在读取整套作答…</p>
    <template v-if="suite && !loading">
      <p v-if="suite.status==='completed' && passages.some(p=>!p.detail)" role="status">部分作答记录已缺失；以下展示保留下来的成绩和详情。</p>
      <nav class="suite-review-parts" aria-label="整套复盘篇章">
        <button v-for="(p,i) in passages" :key="p.entry.assetId" class="btn btn-secondary" :aria-current="i===part?'page':undefined" :disabled="!p.detail" @click="selectPart(i)">{{ p.entry.category }} · {{ p.detail ? `${p.entry.scoreInfo?.correct ?? 0}/${p.entry.scoreInfo?.totalQuestions ?? 0}`:'未提交或记录缺失' }} · {{ duration(p.detail?.attempt.durationMs/1000) }}</button>
      </nav>
      <div class="suite-review-question-nav">
        <select v-model="filter" aria-label="整套题目筛选"><option value="all">全部题</option><option value="wrong">错题</option><option value="blank">未作答</option><option value="marked">标记题</option></select>
        <button v-for="q in questions" :key="q.key" class="btn btn-secondary" :class="{'is-wrong':q.answer.isCorrect===false}" :aria-label="`${q.category} 第 ${q.label} 题`" @click="jump(q)">{{ q.label }}</button>
      </div>
      <details class="suite-review-analysis" open>
        <summary>整套 AI 复盘</summary>
        <p v-if="suite.status!=='completed'">整套完成后生成 AI 诊断；当前可查看已交篇的成绩与解析。</p>
        <p v-if="aiBusy" role="status">正在依据三篇作答生成整套诊断…</p>
        <p v-if="aiError" role="alert">{{ aiError }} <button class="btn-text" :disabled="aiBusy" @click="runAi">重试整套复盘</button></p>
        <p v-if="!aiEnabled">AI 教练已关闭；客观成绩和解析仍可查看。</p>
        <p v-for="message in aiMessages" :key="message.id" class="suite-ai-content">{{ message.content }}</p>
        <div v-if="aiMessages.length" class="suite-ai-references"><span>作答证据：</span><button v-for="q in wrongQuestions" :key="q.key" class="btn-text" @click="jump(q)">{{ q.category }} · {{ q.label }}</button></div>
      </details>
      <details class="suite-review-comparison">
        <summary>同套历次对比（{{ comparisons.length }} 次）</summary>
        <p>重复练习可能受到熟悉度影响，不等同于陌生题迁移能力提升。</p>
        <table v-if="comparisons.length"><thead><tr><th>完成时间</th><th>整套</th><th>用时</th><th>P1</th><th>P2</th><th>P3</th></tr></thead><tbody><tr v-for="row in comparisons" :key="row.suiteId"><td><router-link :to="{name:'PracticeReadingSuiteReview',params:{sessionId:row.suiteId}}">{{ row.completedAt?.slice(0,16).replace('T',' ') }}</router-link></td><td>{{ row.aggregate.correct }}/{{ row.aggregate.totalQuestions }} · {{ row.aggregate.percentage }}%</td><td>{{ duration(row.aggregate.duration) }}</td><td v-for="p in row.passages" :key="p.assetId">{{ p.scoreInfo?.correct }}/{{ p.scoreInfo?.totalQuestions }} · {{ duration(p.scoreInfo?.duration) }}</td></tr></tbody></table>
      </details>
      <template v-if="current">
        <PracticeReadingPage v-if="current.detail && current.resourceAvailable" :key="current.entry.attemptId" :asset-id="current.entry.assetId" :session-id="current.entry.attemptId" :suite-session-id="sessionId" :embedded-suite-review="true" :review-display-maps="displayMaps" @suite-review-part="selectPart" />
        <section v-else class="suite-review-unavailable"><h2>{{ current.entry.category }} · {{ current.entry.title }}</h2><p>{{ current.resourceMessage || '本篇作答尚未提交或已缺失。' }}</p><table v-if="current.detail"><thead><tr><th>题号</th><th>保存的作答</th><th>结果</th></tr></thead><tbody><tr v-for="a in current.detail.attempt.answers" :key="a.questionId"><td>{{ current.displayMap[a.questionId] || a.questionId }}</td><td>{{ Array.isArray(a.answer)?a.answer.join(', '):a.answer || '未作答' }}</td><td>{{ a.isCorrect?'正确':'错误' }}</td></tr></tbody></table></section>
      </template>
    </template>
  </section>
</template>
<script setup>
import {computed,nextTick,onMounted,onBeforeUnmount,ref,watch} from 'vue'
import {useRoute,useRouter} from 'vue-router'
import {suiteWorkflow} from '@/api/suite-workflow.js'
import {readingCoachSettingsApi} from '@/modules/practice-reading/api'
import HistoryExitLink from '@/modules/history/components/HistoryExitLink.vue'
import PracticeReadingPage from './PracticeReadingPage.vue'
const props=defineProps({sessionId:{type:String,required:true}})
const route=useRoute(),router=useRouter(),data=ref(null),loading=ref(true),error=ref(''),filter=ref('all')
const comparisons=ref([]),aiMessages=ref([]),aiBusy=ref(false),aiError=ref(''),aiEnabled=ref(true),redoMode=ref('simulation'),restarting=ref(false)
let generation=0,alive=true,redoKey=''
const suite=computed(()=>data.value?.suite),passages=computed(()=>data.value?.passages || [])
const displayMaps=computed(()=>passages.value.map(p=>p.displayMap))
const part=computed(()=>Math.max(0,Math.min(passages.value.length-1,Number(route.query.part)||0)))
const current=computed(()=>passages.value[part.value])
const continueEntry=computed(()=>suite.value?.status==='active' ? suite.value.sequence.find(e=>e.index===suite.value.currentIndex && e.status!=='submitted') : null)
const modeLabel=computed(()=>({simulation:'模拟机考',classic:'经典练习',stationary:'驻足回顾'})[suite.value?.flowMode])
const allQuestions=computed(()=>passages.value.flatMap((p,i)=>(p.detail?.attempt.answers || []).map(a=>({key:`${i}:${a.questionId}`,part:i,category:p.entry.category,label:p.displayMap[a.questionId] || a.questionId,answer:a}))).sort((a,b)=>parseInt(a.label)-parseInt(b.label)))
const blank=a=>a.answer==null || (Array.isArray(a.answer)?!a.answer.some(v=>String(v).trim()):!String(a.answer).trim())
const wrongQuestions=computed(()=>allQuestions.value.filter(q=>q.answer.isCorrect===false))
const questions=computed(()=>allQuestions.value.filter(q=>filter.value==='all'||filter.value==='wrong'&&q.answer.isCorrect===false||filter.value==='blank'&&blank(q.answer)||filter.value==='marked'&&q.answer.marked))
const duration=value=>{const n=Math.max(0,Math.floor(Number(value)||0));return `${Math.floor(n/60)}分${n%60}秒`}
function selectPart(index, question){rememberPosition();return router.replace({query:{...route.query,part:String(index),suiteSessionId:props.sessionId,question}})}
const positions=new Map()
function rememberPosition(){positions.set(part.value,{left:document.querySelector('#left')?.scrollTop||0,right:document.querySelector('#right')?.scrollTop||0})}
async function locate(){await nextTick(); const q=route.query.question; if(q){let tries=0;const find=()=>{if(!alive)return;const target=[...document.querySelectorAll('#left [data-question-id], #right :is([data-review-question-id],[data-question-id],[name])')].find(e=>e.dataset.reviewQuestionId===q||e.dataset.questionId===q||e.getAttribute('name')===q);if(target)target.scrollIntoView({block:'center'});else if(tries++<30)window.setTimeout(find,100)};find()}else{const p=positions.get(part.value);if(p)window.setTimeout(()=>{document.querySelector('#left')?.scrollTo(0,p.left);document.querySelector('#right')?.scrollTo(0,p.right)},200)}}
async function jump(q){rememberPosition();await router.replace({query:{...route.query,part:String(q.part),suiteSessionId:props.sessionId,question:q.answer.questionId}});await locate()}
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
    if (!aiMessages.value.length) throw new Error('整套诊断尚未完成，请重试。')
  } catch (e) {
    if (alive && id===props.sessionId) aiError.value=e.message || 'AI 尚未配置或暂时不可用，成绩已保留。'
  } finally {
    if (id===props.sessionId) aiBusy.value=false
  }
}
async function load() {
  const g=++generation
  const id=props.sessionId
  loading.value=true
  error.value=''
  data.value=null
  aiMessages.value=[]
  aiBusy.value=false
  aiError.value=''
  comparisons.value=[]
  positions.clear()
  redoKey=''
  try {
    const review=await suiteWorkflow.review(id)
    if (!alive || g!==generation) return
    data.value=review
    redoMode.value=review.suite.flowMode
    const compare=await suiteWorkflow.compare(id)
    if (!alive || g!==generation) return
    comparisons.value=compare.attempts || []
  } catch (e) {
    if (g===generation) error.value=e.message
  } finally {
    if (g===generation) {
      loading.value=false
      void locate()
    }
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
      aiError.value=cached.thread.lastError.message || '上次整套 AI 复盘未完成，可点击重试。'
    } else if (!aiMessages.value.length && enabled) void runAi()
  } catch (e) {
    if (alive && g===generation) aiError.value=e.message || 'AI 暂时不可用，成绩已保留。'
  }
}
async function restart(){if(restarting.value)return;restarting.value=true;error.value='';try{redoKey||=`suite-redo-${crypto.randomUUID()}`;const s=await suiteWorkflow.restart({suiteId:props.sessionId,flowMode:redoMode.value,idempotencyKey:`${redoKey}:${redoMode.value}`});await router.push({name:'PracticeReading',params:{assetId:s.sequence[0].assetId},query:{suiteSessionId:s.sessionId,suiteStart:'1'}})}catch(e){error.value=e.message}finally{restarting.value=false}}
onMounted(load);watch(()=>props.sessionId,load);watch(()=>[route.query.part,route.query.question],locate)
onBeforeUnmount(()=>{alive=false;generation++;void 0})
</script>
<style scoped>
.suite-review{min-width:0;height:100dvh;display:flex;flex-direction:column;overflow:hidden;background:var(--bg,#f7f6f2)}
.suite-review-header .btn,.suite-review-parts .btn,.suite-review-question-nav .btn{min-height:36px;padding:8px 14px;border:1px solid var(--anth-card-border,#ccc);border-radius:8px;background:var(--anth-surface-raised,#fff);cursor:pointer}.suite-review-header .btn:disabled,.suite-review-parts .btn:disabled{opacity:.5;cursor:default}.suite-review select{padding:8px;border:1px solid #ccc;border-radius:6px}.suite-review-actions a{color:inherit}
.suite-review-header,.suite-review-parts,.suite-review-question-nav,.suite-review-analysis,.suite-review-comparison,.suite-review-unavailable{padding:12px 24px;border-bottom:1px solid var(--anth-card-border,#ddd);flex-shrink:0}
.suite-review-analysis,.suite-review-comparison{max-height:24dvh;overflow:auto}.suite-review-question-nav{max-height:20dvh;overflow:auto}.suite-review-unavailable{overflow:auto;min-height:0;flex:1}
.suite-review-header,.suite-review-actions,.suite-review-parts,.suite-review-question-nav,.suite-ai-references{display:flex;gap:12px;align-items:center;flex-wrap:wrap}.suite-review-header{justify-content:space-between}.suite-review-header h1{font-size:24px;margin:0}.suite-review-header p{margin:8px 0 0}.suite-review-parts [aria-current=page]{outline:2px solid var(--primary-color,#d94f24)}.suite-review-question-nav{gap:6px}.suite-review-question-nav .is-wrong{color:var(--danger,#a32d24)}.suite-ai-content{white-space:pre-wrap;line-height:1.7;max-width:1100px}.suite-review table{border-collapse:collapse;width:100%;text-align:left}.suite-review th,.suite-review td{padding:8px;border-bottom:1px solid #ddd}.suite-review-analysis summary,.suite-review-comparison summary{cursor:pointer;font-weight:600}.suite-review-comparison{overflow:auto}
:deep(.suite-navigation){display:none}.suite-review :deep(#runified-root){position:relative;inset:auto;z-index:0;height:auto;flex:1;min-height:0}:deep(.runified .shell){min-height:0}:deep(.runified > .header){position:relative}
@media(max-width:700px){.suite-review-header,.suite-review-parts,.suite-review-question-nav{padding:12px}.suite-review-actions{width:100%}}
</style>
