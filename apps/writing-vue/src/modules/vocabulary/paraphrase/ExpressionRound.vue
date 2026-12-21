<script setup>
import { computed, ref, onMounted, onBeforeUnmount, shallowRef, watch } from 'vue'
import { t } from '@/i18n/index.js'
import { expressionLabel, expressionTitle } from './labels.js'
import { bundledContext, choices, contextFor, normalize } from './expressions.js'
import { getReadingAssetPayload } from '@/api/reading-repository.js'
import { buildRecall } from '@/modules/reading-recall/buildRecall.js'

const props = defineProps({ round: Object, busy: Boolean, active: { type: Boolean, required: true } })
const emit = defineEmits(['answer','finish'])
const { mode, rows, level, reverse } = props.round
const locating = mode === 'locate'
const timed = mode === 'timed'
const index = ref(0)
const row = computed(() => rows[index.value])
const target = computed(() => reverse ? row.value.from : row.value.to)
const selected = ref('')
const context = shallowRef(null)
const results = ref([])
const answered = computed(() => results.value[index.value])
const options = shallowRef([])
const elapsed = ref(0)
const seconds = computed(() => timed ? Math.max(0, rows.length * 30 - elapsed.value) : elapsed.value)
let activeSince = null
let playedMs = 0
let timer
let ended = false

async function prepare() {
  selected.value = ''
  context.value = null
  options.value = locating ? [] : choices(row.value, props.round.choicePool)
  const item = row.value
  if (item.detail?.passage) {
    context.value = bundledContext(item)
    return
  }
  if (item.source !== 'reading' || !item.id) return
  try {
    const { payload } = await getReadingAssetPayload(item.sourceId)
    if (item === row.value) context.value = contextFor(item, buildRecall(payload), level === 'exam')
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
  if (!props.active || ended || answered.value || props.busy) return
  if (timed && elapsedMs() >= rows.length * 30000) return finish()
  const correct = !!value && normalize(value) === normalize(target.value)
  const { key, from, to, source, title, id } = row.value
  results.value.push({ key, from, to, source, title, id, correct, value })
  emit('answer', row.value, correct)
}
function next() {
  if (index.value + 1 >= rows.length) return finish()
  index.value++
  prepare()
}
function finish() {
  if (!props.active || ended || props.busy) return
  ended = true
  pause()
  emit('finish', { id: crypto.randomUUID(), mode, level, reverse, time: Date.now(), total: rows.length, elapsed: elapsed.value,
    hits: results.value.filter(r => r.correct).length, results: results.value })
}
function keydown(event) {
  if (!props.active || props.busy || locating || event.defaultPrevented || event.isComposing || event.keyCode === 229 ||
      event.repeat || event.ctrlKey || event.altKey || event.metaKey || document.querySelector('dialog[open]')) return
  if (event.target instanceof Element && event.target.closest('input, textarea, select, [contenteditable]:not([contenteditable="false"])')) return
  const choice = options.value['abcd'.indexOf(event.key.toLowerCase())]
  if (choice) submit(choice)
}
function elapsedMs() {
  return playedMs + (activeSince === null ? 0 : performance.now() - activeSince)
}
function pause() {
  clearInterval(timer)
  window.removeEventListener('keydown', keydown)
  playedMs = elapsedMs()
  activeSince = null
  elapsed.value = Math.floor(playedMs / 1000)
}
function syncActivity() {
  if (!props.active || ended) return pause()
  if (activeSince !== null) return
  activeSince = performance.now()
  window.addEventListener('keydown', keydown)
  timer = setInterval(() => {
    elapsed.value = Math.floor(elapsedMs() / 1000)
    if (timed && !seconds.value) finish()
  }, 250)
}
onMounted(() => { prepare(); syncActivity() })
watch(() => props.active, syncActivity)
onBeforeUnmount(pause)
</script>

<template>
  <section class="sheet">
    <div class="row">
      <strong>{{ expressionLabel('mode', mode) }} · {{ index + 1 }} / {{ rows.length }}</strong>
      <span>{{ t(timed ? 'expressions.remaining' : 'expressions.elapsed') }} {{ Math.floor(seconds / 60) }}:{{ String(seconds % 60).padStart(2,'0') }}</span>
      <button :disabled="busy" @click="finish">{{ t('expressions.finish') }}</button>
    </div>
    <progress :value="results.length" :max="rows.length"></progress>
    <p>{{ expressionTitle(row) }} {{ row.id }}</p>
    <h2>{{ locating && level === 'advanced' ? row.detail?.meaning || row.why : reverse ? row.to : row.from }}</h2>
    <p v-if="!reverse && context?.stem">{{ context.stem }}</p>
    <template v-if="locating">
      <p v-if="!context">{{ t('expressions.loading-passage') }}</p>
      <p v-else-if="!context.passage" role="alert">{{ t('expressions.missing-passage') }}</p>
      <template v-else>
        <p class="passage" @mouseup="selectText" @keyup="selectText">{{ context.passage }}</p>
        <div class="row" v-if="!answered">
          <input v-model.trim="selected" :placeholder="t('expressions.select')" :aria-label="t('expressions.select')" @keyup.enter="selected && submit(selected)">
          <button @click="selected = ''">{{ t('expressions.clear') }}</button>
          <button :disabled="!selected || busy" class="primary" @click="submit(selected)">{{ t('expressions.submit') }}</button>
        </div>
      </template>
    </template>
    <div v-else class="options">
      <button v-for="(option,i) in options" :key="option" :disabled="!!answered || busy"
        :class="{ right: answered && option === target, wrong: answered && !answered.correct && option === answered.value }"
        @click="submit(option)">{{ 'ABCD'[i] }}　{{ option }}</button>
    </div>
    <button v-if="!answered" :disabled="busy" @click="submit('')">{{ t('expressions.unsure') }}</button>
    <div v-else aria-live="polite">
      <h3>{{ t(answered.correct ? 'expressions.correct' : 'expressions.review') }} · {{ row.from }} → {{ row.to }}</h3>
      <p>{{ row.why }}</p>
      <p v-if="context?.explanation">{{ context.explanation }}</p>
      <p v-if="context?.passage && !locating">{{ context.passage }}</p>
      <details v-if="context?.question"><summary>{{ t('expressions.explanation') }}</summary>
        {{ context.question.answer }} · {{ context.question.explanation }}
      </details>
      <button class="primary" :disabled="busy" @click="next">{{ t(index + 1 === rows.length ? 'expressions.report' : 'expressions.next-question') }}</button>
    </div>
  </section>
</template>

<style scoped>
progress { width:100%; accent-color:var(--anth-accent); margin:16px 0; }
.passage { white-space:pre-line; user-select:text; cursor:text; font-size:18px; line-height:1.85; }
.options { display:grid; gap:12px; grid-template-columns:repeat(auto-fit,minmax(250px,1fr)); margin:24px 0; }
.options button { text-align:left; padding:16px; }
.options button.right:disabled { border-color:var(--anth-success-border); color:var(--anth-success); background:var(--anth-success-soft); opacity:1; }
.options button.wrong:disabled { border-color:var(--anth-danger-border); color:var(--anth-danger); background:var(--anth-danger-soft); opacity:1; }
input { flex:1; }
</style>
