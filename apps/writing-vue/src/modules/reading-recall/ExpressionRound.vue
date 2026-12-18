<script setup>
import { computed, ref, onMounted, onUnmounted, shallowRef } from 'vue'
import { bundledContext, choices, contextFor, normalize } from './expressions.js'
import { getReadingAssetPayload } from '@/api/reading-repository.js'
import { buildRecall } from './buildRecall.js'

const props = defineProps({ round: Object, bank: Array, busy: Boolean })
const emit = defineEmits(['answer','finish'])
const { mode, rows, level, reverse } = props.round
const locating = mode === '原文定位'
const timed = mode === '限时挑战'
const index = ref(0)
const row = computed(() => rows[index.value])
const target = computed(() => reverse ? row.value.from : row.value.to)
const selected = ref('')
const context = shallowRef(null)
const results = ref([])
const answered = computed(() => results.value[index.value])
const options = shallowRef([])
const start = Date.now()
const elapsed = ref(0)
const seconds = computed(() => timed ? Math.max(0, rows.length * 30 - elapsed.value) : elapsed.value)
let timer
let ended = false

async function prepare() {
  selected.value = ''
  context.value = null
  options.value = locating ? [] : choices(row.value, props.bank, reverse)
  const item = row.value
  if (item.detail?.passage) {
    context.value = bundledContext(item)
    return
  }
  if (item.source !== 'reading' || !item.id) return
  try {
    const { payload } = await getReadingAssetPayload(item.sourceId)
    if (item === row.value) context.value = contextFor(item, buildRecall(payload), level === '实战')
  } catch {
    if (item === row.value) context.value = {}
  }
}
function selectText(event) {
  if (answered.value) return
  const range = window.getSelection()
  if (range && event.currentTarget.contains(range.anchorNode) && event.currentTarget.contains(range.focusNode)) {
    selected.value = range.toString().trim()
  }
}
function submit(value) {
  if (ended || answered.value || props.busy) return
  if (timed && Date.now() - start >= rows.length * 30000) return finish()
  const correct = !!value && normalize(value) === normalize(target.value)
  const { key, from, to, title, id } = row.value
  results.value.push({ key, from, to, title, id, correct, value })
  emit('answer', row.value, correct)
}
function next() {
  if (index.value + 1 >= rows.length) return finish()
  index.value++
  prepare()
}
function finish() {
  if (ended || props.busy) return
  ended = true
  clearInterval(timer)
  emit('finish', { id: crypto.randomUUID(), mode, time: Date.now(), total: rows.length, elapsed: elapsed.value,
    hits: results.value.filter(r => r.correct).length, results: results.value })
}
function keydown(event) {
  if (event.repeat || event.ctrlKey || event.altKey || event.metaKey || props.busy || locating) return
  const choice = options.value['abcd'.indexOf(event.key.toLowerCase())]
  if (choice) submit(choice)
}
onMounted(() => {
  prepare()
  window.addEventListener('keydown', keydown)
  timer = setInterval(() => {
    elapsed.value = Math.floor((Date.now() - start) / 1000)
    if (timed && !seconds.value) finish()
  }, 250)
})
onUnmounted(() => {
  clearInterval(timer)
  window.removeEventListener('keydown', keydown)
})
</script>

<template>
  <section class="sheet">
    <div class="row">
      <strong>{{ mode }} · {{ index + 1 }} / {{ rows.length }}</strong>
      <span>{{ timed ? '剩余' : '用时' }} {{ Math.floor(seconds / 60) }}:{{ String(seconds % 60).padStart(2,'0') }}</span>
      <button :disabled="busy" @click="finish">结束本轮</button>
    </div>
    <progress :value="results.length" :max="rows.length"></progress>
    <p>{{ row.title }} {{ row.id }}</p>
    <h2>{{ locating && level === '进阶' ? row.detail?.meaning || row.why : reverse ? row.to : row.from }}</h2>
    <p v-if="!reverse && context?.stem">{{ context.stem }}</p>
    <template v-if="locating">
      <p v-if="!context">正在读取原文…</p>
      <p v-else-if="!context.passage" role="alert">无法定位原文，请结束本轮后重新加载题库。</p>
      <template v-else>
        <p class="passage" @mouseup="selectText" @keyup="selectText">{{ context.passage }}</p>
        <div class="row" v-if="!answered">
          <input v-model.trim="selected" placeholder="划选原文或输入对应表达" @keyup.enter="selected && submit(selected)">
          <button @click="selected = ''">清除</button>
          <button :disabled="!selected || busy" class="primary" @click="submit(selected)">提交定位</button>
        </div>
      </template>
    </template>
    <div v-else class="options">
      <button v-for="(option,i) in options" :key="option" :disabled="!!answered || busy"
        :class="{ right: answered && option === target, wrong: answered && !answered.correct && option === answered.value }"
        @click="submit(option)">{{ 'ABCD'[i] }}　{{ option }}</button>
    </div>
    <button v-if="!answered" :disabled="busy" @click="submit('')">不确定</button>
    <div v-else aria-live="polite">
      <h3>{{ answered.correct ? '正确' : '再记一次' }} · {{ row.from }} → {{ row.to }}</h3>
      <p>{{ row.why }}</p>
      <p v-if="context?.explanation">{{ context.explanation }}</p>
      <p v-if="context?.passage && !locating">{{ context.passage }}</p>
      <details v-if="context?.question"><summary>查看原题答案和解析</summary>
        {{ context.question.answer }} · {{ context.question.explanation }}
      </details>
      <button class="primary" :disabled="busy" @click="next">{{ index + 1 === rows.length ? '查看报告' : '下一题 →' }}</button>
    </div>
  </section>
</template>

<style scoped>
progress { width:100%; accent-color:var(--blue); margin:16px 0; }
.passage { white-space:pre-line; user-select:text; cursor:text; font-size:18px; line-height:1.85; }
.options { display:grid; gap:12px; grid-template-columns:repeat(auto-fit,minmax(250px,1fr)); margin:24px 0; }
.options button { text-align:left; padding:16px; }
.options .right { border-color:#23885c; background:#279e6426; opacity:1; }
.options .wrong { border-color:#d45448; background:#d4544826; opacity:1; }
input { flex:1; }
</style>
