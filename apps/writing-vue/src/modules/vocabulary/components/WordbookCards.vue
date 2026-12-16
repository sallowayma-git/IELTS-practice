<template>
  <section class="card wordbook-cards" aria-labelledby="wordbook-cards-title" @keydown="onKey">
    <header>
      <div>
        <h3 id="wordbook-cards-title" ref="heading" tabindex="-1">{{ t(modeLabel) }}</h3>
        <p class="section-meta">{{ title }} · {{ Math.min(index + 1, queue.length) }} / {{ queue.length }}</p>
      </div>
      <button class="btn btn-secondary" :disabled="saving" @click="emit('close')">{{ t('vocabulary.close') }}</button>
    </header>
    <template v-if="current">
      <div class="wordbook-cards__word" lang="en" @touchstart.passive="startSwipe" @touchend.passive="endSwipe"
        @touchcancel="swipeStart = null">{{ current.term }}</div>
      <p v-if="current.phonetic" class="section-meta">{{ current.phonetic }}</p>
      <button class="btn btn-secondary" @click="player.playOnce(current.term)">{{ t('vocabulary.read-term') }}</button>
      <template v-if="mode === 'browse' || mode === 'copy' || revealed">
        <p v-if="current.definition">{{ current.definition }}</p>
        <p v-if="current.example" class="section-meta">{{ current.example }}</p>
      </template>
      <div v-if="mode === 'browse'" class="wordbook-cards__actions">
        <button class="btn btn-secondary" :disabled="index === 0" @click="move(-1)">{{ t('vocabulary.previous') }}</button>
        <button class="btn btn-primary" @click="autoplay = !autoplay">{{ t(autoplay ? 'vocabulary.pause-cards' : 'vocabulary.autoplay-cards') }}</button>
        <button class="btn btn-secondary" :disabled="index + 1 === words.length" @click="move(1)">{{ t('vocabulary.next') }}</button>
        <label><input v-model="readMeaning" type="checkbox"> {{ t('vocabulary.read-translation') }}</label>
        <label><input v-model="spell" type="checkbox"> {{ t('vocabulary.spell-letters') }}</label>
      </div>
      <form v-else-if="mode === 'copy'" class="wordbook-cards__actions" @submit.prevent="checkCopy">
        <label>{{ t('vocabulary.type-displayed-word') }}
          <input ref="copyInput" v-model="typed" class="input" autocomplete="off" spellcheck="false">
        </label>
        <button class="btn btn-primary" :disabled="!typed.trim()">{{ t('vocabulary.next') }}</button>
      </form>
      <template v-else-if="mode === 'pronunciation'">
        <WordPronunciationRecording :key="current.id" @recording-start="player.stop()" />
        <div class="wordbook-cards__actions">
          <button class="btn btn-secondary" :aria-pressed="revealed" @click="revealed = !revealed">{{ t('vocabulary.show-card-meaning') }}</button>
          <button class="btn btn-secondary" :aria-pressed="Boolean(current.pronunciationRisk)" :disabled="marking"
            @click="emit('mark-pronunciation', current)">{{ t('vocabulary.pronunciation-risk') }}</button>
          <button class="btn btn-primary" :disabled="marking" @click="move(1)">{{ t('vocabulary.next') }}</button>
        </div>
      </template>
      <div v-else class="wordbook-cards__actions">
        <button class="btn btn-secondary" :disabled="saving || Boolean(pending)" :aria-pressed="revealed" @click="revealed = !revealed">{{ t('vocabulary.show-card-meaning') }}</button>
        <button class="btn btn-secondary" :disabled="saving || Boolean(pending)" @click="rate(0)">{{ t('vocabulary.card-forgot') }}</button>
        <button class="btn btn-primary" :disabled="saving || Boolean(pending)" @click="rate(2)">{{ t('vocabulary.card-recognized') }}</button>
        <button v-if="pending && !saving" class="btn btn-secondary" @click="saveRating">{{ t('vocabulary.retry') }}</button>
      </div>
    </template>
    <p v-else role="status">{{ t('vocabulary.card-round-complete', { count: queue.length }) }}</p>
    <p v-if="mode === 'recognition'" role="status">{{ t('vocabulary.card-miss-count', { count: misses.length }) }}</p>
    <div v-if="!current && misses.length" class="wordbook-cards__actions">
      <button class="btn btn-secondary" @click="reviewMisses">{{ t('vocabulary.retry-missed-words') }}</button>
      <button class="btn btn-secondary" @click="exportMisses">{{ t('vocabulary.export-card-misses') }}</button>
    </div>
    <p v-if="error" class="inline-message inline-message-error" role="alert">{{ error }}</p>
  </section>
</template>

<script setup>
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { recordVocabAnswer } from '@/api/enrichment-repository.js'
import { formatUiError, t } from '@/i18n/index.js'
import { downloadTextFile } from '@/modules/history/export.js'
import { createWordPlayer } from '../dictation/dictationAudio.js'
import { useDictationSettings } from '../dictation/dictationSettings.js'
import { spellingMatches } from '../dictation/spellingMatch.js'
import WordPronunciationRecording from './WordPronunciationRecording.vue'

const props = defineProps({
  id: { type: String, required: true },
  mode: { type: String, required: true },
  title: { type: String, required: true },
  words: { type: Array, required: true },
  listId: { type: String, default: null },
  marking: { type: Boolean, default: false }
})
const emit = defineEmits(['changed', 'close', 'mark-pronunciation'])
const modeLabel = {
  browse: 'vocabulary.browse-cards', recognition: 'vocabulary.recognition-cards',
  copy: 'vocabulary.copy-spelling', pronunciation: 'vocabulary.pronunciation-practice'
}[props.mode]
const index = ref(0)
const queue = ref(props.words)
const current = computed(() => queue.value[index.value])
const revealed = ref(false)
const autoplay = ref(false)
const readMeaning = ref(false)
const spell = ref(false)
const typed = ref('')
const copyInput = ref(null)
const heading = ref(null)
const saving = ref(false)
defineExpose({ saving })
const pending = ref(null)
const error = ref('')
const misses = ref([])
let sessionId = props.id
let swipeStart = null
const { settings } = useDictationSettings()
const player = createWordPlayer(() => settings.value)

onMounted(() => (copyInput.value || heading.value)?.focus())
onBeforeUnmount(() => player.stop())

watch([index, autoplay, readMeaning, spell], async (_, __, onCleanup) => {
  let stopped = false
  let timer
  onCleanup(() => {
    stopped = true
    clearTimeout(timer)
    player.stop()
  })
  if (!autoplay.value || !current.value) return
  const { term, definition } = current.value
  await player.playOnce(term)
  if (!stopped && spell.value) await player.spellLetters(term)
  if (!stopped && readMeaning.value && definition) await player.speakText(definition, 'zh-CN', 1)
  if (stopped) return
  timer = setTimeout(() => {
    if (index.value + 1 < queue.value.length) move(1)
    else autoplay.value = false
  }, 2200)
})

function move(step) {
  player.stop()
  index.value = Math.max(0, Math.min(queue.value.length, index.value + step))
  revealed.value = false
  typed.value = ''
  error.value = ''
}

function checkCopy() {
  if (!spellingMatches(current.value.term, typed.value)) {
    error.value = t('vocabulary.copy-spelling-retry')
    return
  }
  move(1)
  void nextTick(() => copyInput.value?.focus())
}

function rate(grade) {
  if (saving.value || pending.value || !current.value) return
  pending.value = {
    requestId: crypto.randomUUID(), itemId: current.value.id, listId: props.listId, sessionId,
    recognition: grade, grade, spellingAnswer: null, spellingMisses: 0, skipped: false,
    cycleType: null, intraCycles: 0, answeredAt: new Date().toISOString(), final: true, intraGrades: []
  }
  void saveRating()
}

async function saveRating() {
  if (saving.value || !pending.value) return
  saving.value = true
  const command = pending.value
  try {
    const result = await recordVocabAnswer(command, { recognitionOnly: true })
    if (!result.item) throw new Error(t('vocabulary.could-not-save-the-entry-try-again'))
    if (command.grade === 0) misses.value.push(current.value)
    pending.value = null
    emit('changed')
    move(1)
  } catch (failure) {
    error.value = formatUiError(failure, 'vocabulary.could-not-save-the-entry-try-again')
  } finally {
    saving.value = false
  }
}

function reviewMisses() {
  queue.value = misses.value
  misses.value = []
  sessionId = crypto.randomUUID()
  move(-index.value)
  void nextTick(() => heading.value?.focus())
}

function exportMisses() {
  const text = misses.value.map(item => [item.term, item.definition]
    .map(value => String(value ?? '').replace(/[\t\r\n]+/g, ' ')).join('\t')).join('\n')
  downloadTextFile('recognition-mistakes.txt', text, 'text/plain;charset=utf-8')
}

function onKey(event) {
  if (props.mode !== 'recognition' || !current.value || event.altKey || event.ctrlKey || event.metaKey || event.repeat) return
  if (['ArrowLeft', 'ArrowRight'].includes(event.key)) {
    event.preventDefault()
    rate(event.key === 'ArrowLeft' ? 0 : 2)
  }
}

function startSwipe(event) {
  swipeStart = event.touches.length === 1 ? event.touches[0] : null
}

function endSwipe(event) {
  if (!swipeStart || props.mode !== 'recognition') return
  const { clientX, clientY } = event.changedTouches[0]
  const x = clientX - swipeStart.clientX
  const y = clientY - swipeStart.clientY
  swipeStart = null
  if (Math.abs(x) >= 55 && Math.abs(x) > Math.abs(y)) rate(x < 0 ? 0 : 2)
}
</script>

<style scoped>
.wordbook-cards { display: grid; justify-items: center; gap: var(--anth-space-3); text-align: center; }
.wordbook-cards header { display: flex; justify-content: space-between; align-items: start; width: 100%; text-align: start; }
.wordbook-cards header h3, .wordbook-cards p { margin: 0; }
.wordbook-cards__word { font-family: var(--font-serif, Georgia); font-size: clamp(2rem, 6vw, 4rem); overflow-wrap: anywhere; max-width: 100%; }
.wordbook-cards__actions { display: flex; flex-wrap: wrap; align-items: center; justify-content: center; gap: var(--anth-space-2); }
</style>
