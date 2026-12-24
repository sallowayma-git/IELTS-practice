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
  <section class="card round">
    <div class="round__row round__head">
      <strong>{{ expressionLabel('mode', mode) }} · {{ index + 1 }} / {{ rows.length }}</strong>
      <span>{{ t(timed ? 'expressions.remaining' : 'expressions.elapsed') }} {{ Math.floor(seconds / 60) }}:{{ String(seconds % 60).padStart(2,'0') }}</span>
      <button class="btn btn-secondary btn-sm" type="button" :disabled="busy" @click="finish">{{ t('expressions.finish') }}</button>
    </div>
    <progress :value="results.length" :max="rows.length"></progress>
    <p>{{ expressionTitle(row) }} {{ row.id }}</p>
    <h2>{{ locating && level === 'advanced' ? row.detail?.meaning || row.why : reverse ? row.to : row.from }}</h2>
    <p v-if="!reverse && context?.stem">{{ context.stem }}</p>
    <template v-if="locating">
      <p v-if="!context" class="section-meta" role="status">{{ t('expressions.loading-passage') }}</p>
      <p v-else-if="!context.passage" class="inline-message inline-message-error" role="alert">{{ t('expressions.missing-passage') }}</p>
      <template v-else>
        <p class="passage" @mouseup="selectText" @keyup="selectText">{{ context.passage }}</p>
        <div class="round__row" v-if="!answered">
          <input class="input round__answer" v-model.trim="selected" :placeholder="t('expressions.select')" :aria-label="t('expressions.select')" @keyup.enter="selected && submit(selected)">
          <button class="btn btn-ghost" type="button" @click="selected = ''">{{ t('expressions.clear') }}</button>
          <button class="btn btn-primary" type="button" :disabled="!selected || busy" @click="submit(selected)">{{ t('expressions.submit') }}</button>
        </div>
      </template>
    </template>
    <div v-else class="options">
      <button v-for="(option,i) in options" :key="option" class="btn btn-secondary" type="button" :disabled="!!answered || busy"
        :class="{ right: answered && option === target, wrong: answered && !answered.correct && option === answered.value }"
        @click="submit(option)">{{ 'ABCD'[i] }}　{{ option }}</button>
    </div>
    <button v-if="!answered" class="btn btn-ghost round__aside" type="button" :disabled="busy" @click="submit('')">{{ t('expressions.unsure') }}</button>
    <div v-else aria-live="polite">
      <h3>{{ t(answered.correct ? 'expressions.correct' : 'expressions.review') }} · {{ row.from }} → {{ row.to }}</h3>
      <p>{{ row.why }}</p>
      <p v-if="context?.explanation">{{ context.explanation }}</p>
      <p v-if="context?.passage && !locating">{{ context.passage }}</p>
      <details v-if="context?.question"><summary>{{ t('expressions.explanation') }}</summary>
        {{ context.question.answer }} · {{ context.question.explanation }}
      </details>
      <button class="btn btn-primary" type="button" :disabled="busy" @click="next">{{ t(index + 1 === rows.length ? 'expressions.report' : 'expressions.next-question') }}</button>
    </div>
  </section>
</template>

<style scoped>
.round { display: grid; grid-template-columns: minmax(0, 1fr); gap: var(--anth-space-3); }
.round h2, .round h3, .round p { margin: 0; }
.round__row { display: flex; flex-wrap: wrap; align-items: center; gap: var(--anth-space-2); }
.round__head { justify-content: space-between; }
.round__aside { justify-self: start; }
.round .round__answer { flex: 1 1 12rem; width: auto; }
progress { width: 100%; accent-color: var(--anth-accent); }
.passage { white-space: pre-line; user-select: text; cursor: text; font-size: 18px; line-height: 1.85; }
.options { display: grid; gap: var(--anth-space-3); grid-template-columns: repeat(auto-fit, minmax(min(100%, 250px), 1fr)); margin-block: var(--anth-space-3); }
.options .btn { justify-content: flex-start; min-height: 52px; padding: var(--anth-space-3) var(--anth-space-4); text-align: left; }
.options .btn.right:disabled { border-color: var(--anth-success-border); background: var(--anth-success-soft); color: var(--anth-success); opacity: 1; }
.options .btn.wrong:disabled { border-color: var(--anth-danger-border); background: var(--anth-danger-soft); color: var(--anth-danger); opacity: 1; }
</style>
