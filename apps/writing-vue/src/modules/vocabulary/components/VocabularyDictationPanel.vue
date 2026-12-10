<template>
  <section class="card dictation-panel" aria-labelledby="dictation-heading" data-vocab-dictation>
    <div class="dictation-panel__header">
      <div>
        <h2 id="dictation-heading">{{ t('vocabulary.local-dictation') }}</h2>
        <p v-if="round && !configuring" class="section-meta">{{ roundTitle }} · {{ answered }} / {{ total }}</p>
      </div>
      <button v-if="round && !configuring && !round.pending" class="btn btn-secondary btn-sm" type="button" :disabled="busy" @click="configuring = true">{{ t('vocabulary.change-word-pool') }}</button>
    </div>

    <p v-if="error" class="inline-message inline-message-error" role="alert">{{ error }}</p>
    <p v-if="loading" class="section-meta" role="status">{{ t('vocabulary.loading-dictation-progress') }}</p>
    <button v-else-if="!ready" class="btn btn-secondary" type="button" @click="initialize">{{ t('vocabulary.retry-loading') }}</button>
    <form v-else-if="configuring" class="dictation-panel__form" @submit.prevent="startFromPool">
      <label class="field">
        <span class="field-label">{{ t('vocabulary.dictation-word-pool') }}</span>
        <select v-model="pool" class="select" :disabled="busy">
          <option v-for="(label, value) in pools" :key="value" :value="value">{{ label }}</option>
        </select>
      </label>
      <fieldset v-if="pool === 'lists'" class="dictation-panel__lists" :disabled="busy">
        <legend>{{ t('vocabulary.choose-word-lists') }}</legend>
        <label v-for="list in listOptions" :key="list.id">
          <input v-model="chosenLists" type="checkbox" :value="list.id"> {{ dictationListTitle(list) }}
        </label>
      </fieldset>
      <div v-if="pool === 'lists' && books.length" class="dictation-panel__chapters">
        <label class="field">
          <span class="field-label">{{ t('vocabulary.view-book-chapters') }}</span>
          <select class="select" :value="chapterBookId" :disabled="busy" @change="showChapters($event.target.value)">
            <option value="">{{ t('vocabulary.choose-a-vocabulary-book') }}</option>
            <option v-for="book in books" :key="book.id" :value="book.id">{{ book.title }}</option>
          </select>
        </label>
        <fieldset v-if="chapterBookId && loadedChapters[chapterBookId]?.length" class="dictation-panel__lists" :disabled="busy">
          <legend>{{ t('vocabulary.choose-chapters') }}</legend>
          <label v-for="chapter in loadedChapters[chapterBookId]" :key="chapter.id">
            <input v-model="chosenLists" type="checkbox" :value="chapter.id"> {{ chapter.title }}
          </label>
        </fieldset>
        <p v-else-if="chapterBookId && loadedChapters[chapterBookId]" class="section-meta">{{ t('vocabulary.this-vocabulary-book-has-no-separate-chapters') }}</p>
      </div>
      <label v-if="pool === 'dictationMistakes'" class="field">
        <span class="field-label">{{ t('vocabulary.misspelled-at-least') }}</span>
        <select v-model.number="minimumMisses" class="select" :disabled="busy">
          <option v-for="count in [1, 2, 3]" :key="count" :value="count">{{ count }} {{ t('vocabulary.times') }}</option>
        </select>
      </label>
      <div class="dictation-panel__actions">
        <button class="btn btn-primary" type="submit" :disabled="busy || (pool === 'lists' && !chosenLists.length)">{{ t('vocabulary.start-dictation') }}</button>
        <button v-if="round" class="btn btn-secondary" type="button" :disabled="busy" @click="configuring = false">{{ t('vocabulary.resume-last-round') }}</button>
      </div>
    </form>

    <div v-else-if="round.pending" class="dictation-panel__feedback">
      <p role="status">{{ busy ? t('vocabulary.saving-answer') : t('vocabulary.this-answer-is-waiting-to-be-saved') }}</p>
      <button v-if="!busy" class="btn btn-secondary" type="button" @click="finishPending">{{ t('vocabulary.retry-save') }}</button>
    </div>

    <div v-else-if="feedbackItem" class="dictation-panel__feedback" data-dictation-feedback>
      <p class="section-meta" role="status">{{ verdict }}</p>
      <div class="dictation-panel__actions">
        <strong lang="en" class="dictation-panel__term">{{ feedbackItem.term }}</strong>
        <WordPronunciation :term="feedbackItem.term" />
        <button type="button" class="btn btn-secondary btn-sm" :disabled="busy" :aria-pressed="isFavorite"
          @click="toggleFavorite">{{ isFavorite ? t('vocabulary.saved') : t('vocabulary.save-word') }}</button>
      </div>
      <p v-if="feedbackItem.phonetic" lang="en">{{ feedbackItem.phonetic }}</p>
      <p v-if="round.feedback.spellingAnswer && round.feedback.correct === false">{{ t('vocabulary.your-spelling') }}<span lang="en">{{ round.feedback.spellingAnswer }}</span></p>
      <p v-if="feedbackItem.definition">{{ feedbackItem.definition }}</p>
      <p v-if="feedbackItem.example" lang="en">{{ feedbackItem.example }}</p>
      <button ref="nextButton" class="btn btn-primary" type="button" :disabled="busy" @click="advance">{{ round.remaining.length ? t('vocabulary.next-word') : t('vocabulary.round-results') }}</button>
    </div>

    <form v-else-if="current" class="dictation-panel__form" data-dictation-prompt @submit.prevent="submitAnswer(false)">
      <div class="dictation-panel__actions">
        <WordPronunciation :key="current.id" :term="current.term" blind />
      </div>
      <label class="field">
        <span class="field-label">{{ t('vocabulary.type-the-word-you-heard') }}</span>
        <input ref="answerInput" v-model="typed" class="input" :maxlength="DICTATION_ANSWER_MAX_BYTES" autocomplete="off"
          autocapitalize="off" spellcheck="false" :disabled="busy" lang="en">
      </label>
      <div class="dictation-panel__actions">
        <button class="btn btn-primary" type="submit" :disabled="busy || !typed.trim()">{{ t('vocabulary.submit-spelling') }}</button>
        <button class="btn btn-secondary" type="button" :disabled="busy" @click="submitAnswer(true)">{{ t('vocabulary.skip') }}</button>
      </div>
    </form>

    <div v-else class="dictation-panel__feedback" data-dictation-summary>
      <h3>{{ t('vocabulary.round-complete') }}</h3>
      <p>{{ t('vocabulary.correct') }} {{ round.counts.correct }} {{ t('vocabulary.incorrect') }} {{ round.counts.wrong }} {{ t('vocabulary.skipped') }} {{ round.counts.skipped }}</p>
      <button v-if="retryItems.length" class="btn btn-primary" type="button" :disabled="busy" @click="retryMissed">{{ t('vocabulary.retry-this-round-s-missed-words') }}{{ retryItems.length }}）</button>
    </div>
  </section>
</template>

<script>
let snapshotWrite = Promise.resolve()
</script>

<script setup>
import { t, formatUiError } from '../../../i18n/index.js'
import { computed, nextTick, onBeforeUnmount, onMounted, ref, shallowRef } from 'vue'
import { listBooks, listBookUnits } from '@/api/vocabulary-books.js'
import { listVocabDictationMistakes, recordVocabDictationAnswer } from '@/api/vocab-dictation-repository.js'
import { readPreferenceStrict, useTauriPreferences } from '@/composables/useTauriPreferences.js'
import { bookStudyListId, loadCustomVocabLists, loadStudyVocabulary, VOCAB_CUSTOM_LISTS_KEY } from '@/modules/vocabulary/vocabStudyLists.js'
import {
  DICTATION_ANSWER_MAX_BYTES, DICTATION_FAVORITES_ID, DICTATION_SNAPSHOT_KEY, DICTATION_SPELLING_LIST_ID,
  dictationListTitle, changeDictationFavorite, dictationMistakeItems, discardMissingDictationItem, finishDictationAnswer,
  newDictationRound, prepareDictationAnswer, restoreDictationRound
} from '@/modules/vocabulary/vocabDictationCore.js'
import WordPronunciation from './WordPronunciation.vue'

const props = defineProps({
  items: { type: Array, required: true },
  studyLists: { type: Array, required: true },
  activeListId: { type: String, required: true },
  requestedList: { type: Object, default: null }
})
const emit = defineEmits(['favorites-changed'])
const preferences = useTauriPreferences()
const pools = { get listeningMistakes() { return t('vocabulary.all-listening-mistakes') }, get dictationMistakes() { return t('vocabulary.words-missed-in-dictation') }, get favorites() { return t('vocabulary.dictation-favourites') }, get lists() { return t('vocabulary.selected-word-lists') } }
// Version-one snapshots store the original titles. Keep those values stable.
const roundTitles = {
  listeningMistakes: '听力综合错词',
  dictationMistakes: '已听写错词',
  favorites: '听写收藏',
  lists: '指定词表',
  retry: '本轮错词重试'
}
const pool = ref(props.requestedList ? 'lists' : 'listeningMistakes')
const minimumMisses = ref(1)
const chosenLists = ref([props.requestedList?.id || props.activeListId])
const books = ref([])
const chapterBookId = ref('')
const loadedChapters = ref({})
const favorites = ref([])
const round = shallowRef(null)
const loading = ref(true)
const ready = ref(false)
const busy = ref(false)
const error = ref('')
const configuring = ref(true)
const typed = ref('')
const answerInput = ref(null)
const nextButton = ref(null)
let alive = true

const byId = computed(() => new Map(props.items.map(item => [item.id, item])))
const current = computed(() => byId.value.get(round.value?.remaining[0]))
const feedbackItem = computed(() => byId.value.get(round.value?.feedback?.itemId))
const isFavorite = computed(() => favorites.value.includes(feedbackItem.value?.id))
const answered = computed(() => Object.values(round.value?.counts || {}).reduce((sum, count) => sum + count, 0))
const total = computed(() => answered.value + (round.value?.remaining.length || 0))
const roundTitle = computed(() => {
  const title = round.value?.title || '听写'
  const pick = Object.keys(roundTitles).find((name) => roundTitles[name] === title)
  if (pick === 'retry') return t('vocabulary.retry-missed-words')
  return pools[pick] || (title === '听写' ? t('vocabulary.dictation') : title)
})
const retryItems = computed(() => (round.value?.missed || []).map(id => byId.value.get(id)).filter(Boolean))
const verdict = computed(() => round.value?.feedback?.correct === null ? t('vocabulary.skipped-2') : round.value?.feedback?.correct ? t('vocabulary.correct-spelling') : t('vocabulary.incorrect-spelling'))
const listOptions = computed(() => [...new Map([
  ...props.studyLists,
  ...books.value.map(book => ({ id: bookStudyListId(book.id), title: book.title })),
  ...[props.requestedList].filter(Boolean)
].map(list => [list.id, list])).values()])

// Settings may unmount this panel. Block the change only while a write is in flight.
defineExpose({ hasPendingSaves: busy })

async function persist(next) {
  if (!alive) return
  const saving = snapshotWrite.then(async () => {
    if (!alive) return
    await preferences.setDurable(DICTATION_SNAPSHOT_KEY, next)
    if (alive) round.value = next
  })
  snapshotWrite = saving.catch(() => {})
  await saving
}

async function focusPrompt() {
  await nextTick()
  if (feedbackItem.value) nextButton.value?.focus()
  else answerInput.value?.focus()
}

async function initialize() {
  loading.value = true
  ready.value = false
  error.value = ''
  try {
    await snapshotWrite
    const [saved, lists, availableBooks] = await Promise.all([
      readPreferenceStrict(DICTATION_SNAPSHOT_KEY, null), loadCustomVocabLists(), listBooks().catch(() => [])
    ])
    if (!alive) return
    favorites.value = lists.find(list => list.id === DICTATION_FAVORITES_ID)?.members || []
    books.value = availableBooks
    round.value = restoreDictationRound(saved, props.items)
    configuring.value = !round.value || Boolean(props.requestedList && !round.value.pending)
    ready.value = true
  } catch (failure) {
    error.value = formatUiError(failure, 'vocabulary.could-not-load-dictation-progress')
  } finally {
    loading.value = false
  }
  if (round.value?.pending) await finishPending()
}

function showChapters(bookId) {
  chapterBookId.value = bookId
  if (!bookId || loadedChapters.value[bookId]) return
  return run(async () => {
    const units = await listBookUnits(bookId)
    loadedChapters.value[bookId] = units.map(unit => ({ id: bookStudyListId(bookId, unit.id), title: unit.title }))
  })
}

async function poolItems() {
  if (pool.value === 'dictationMistakes') return dictationMistakeItems(props.items, await listVocabDictationMistakes(), minimumMisses.value)
  if (pool.value === 'favorites') return favorites.value.map(id => byId.value.get(id)).filter(Boolean)
  const ids = pool.value === 'listeningMistakes' ? [DICTATION_SPELLING_LIST_ID] : chosenLists.value
  const lists = await Promise.all(ids.map(id => loadStudyVocabulary(id, props.items)))
  if (lists.some((list, index) => list.listId !== ids[index])) throw new Error(t('vocabulary.selected-lists-are-unavailable-choose-them-again'))
  return lists.flatMap(list => list.items)
}

async function startRound(items, title) {
  const next = newDictationRound(items, { sessionId: crypto.randomUUID(), title })
  if (!next) throw new Error(t('vocabulary.this-pool-has-no-words-available-for'))
  await persist(next)
  typed.value = ''
  configuring.value = false
}

async function run(action) {
  if (!alive || busy.value) return
  busy.value = true
  error.value = ''
  try {
    await action()
  } catch (failure) {
    error.value = formatUiError(failure, 'vocabulary.could-not-save-dictation-progress')
  } finally {
    busy.value = false
  }
  await focusPrompt()
}

function startFromPool() {
  return run(async () => startRound(await poolItems(), roundTitles[pool.value]))
}

async function sendPending() {
  if (!alive) return
  const pendingRound = round.value
  let result
  try {
    result = await recordVocabDictationAnswer(pendingRound.pending)
  } catch (failure) {
    if (failure?.code === 'vocab.dictation_item_missing') {
      await persist(discardMissingDictationItem(pendingRound))
      error.value = t('vocabulary.the-word-was-removed-dictation-has-continued')
      typed.value = ''
    } else if (failure?.code === 'vocab.dictation_invalid_spelling') {
      await persist({ ...pendingRound, pending: null })
      error.value = t('vocabulary.this-spelling-was-not-saved-edit-it')
      typed.value = pendingRound.pending.spellingAnswer || ''
    } else {
      throw failure
    }
    return
  }
  await persist(finishDictationAnswer(pendingRound, result))
  typed.value = ''
}

function finishPending() {
  if (round.value?.pending) return run(sendPending)
}

function submitAnswer(skipped) {
  return run(async () => {
    const command = prepareDictationAnswer(round.value, {
      requestId: crypto.randomUUID(), spellingAnswer: typed.value, skipped, answeredAt: new Date().toISOString()
    })
    if (!command) return
    await persist({ ...round.value, pending: command })
    await sendPending()
  })
}

function advance() {
  return run(() => persist({ ...round.value, feedback: null }))
}

function retryMissed() {
  return run(() => startRound(retryItems.value, roundTitles.retry))
}

function toggleFavorite() {
  const itemId = feedbackItem.value?.id
  if (!itemId) return
  return run(async () => {
    const lists = await loadCustomVocabLists()
    if (!alive) return
    const members = lists.find(list => list.id === DICTATION_FAVORITES_ID)?.members || []
    const updated = changeDictationFavorite(lists, itemId, !members.includes(itemId))
    await preferences.setDurable(VOCAB_CUSTOM_LISTS_KEY, updated)
    favorites.value = updated.find(list => list.id === DICTATION_FAVORITES_ID).members
    emit('favorites-changed', updated)
  })
}

onMounted(initialize)
onBeforeUnmount(() => { alive = false })
</script>

<style scoped>
.dictation-panel { display: grid; gap: var(--anth-space-4); width: min(100%, 52rem); margin-inline: auto; }
.dictation-panel :is(h2, h3, p) { margin: 0; }
.dictation-panel__header, .dictation-panel__actions { display: flex; flex-wrap: wrap; align-items: center; gap: var(--anth-space-2); }
.dictation-panel__header { justify-content: space-between; }
.dictation-panel__form, .dictation-panel__feedback { display: grid; justify-items: start; gap: var(--anth-space-3); }
.dictation-panel__form .field { width: min(100%, 28rem); }
.dictation-panel__chapters { display: grid; gap: var(--anth-space-2); width: min(100%, 28rem); }
.dictation-panel__lists { display: grid; gap: var(--anth-space-2); max-height: 14rem; overflow: auto; width: min(100%, 28rem); }
.dictation-panel__term { font-size: var(--anth-text-xl); overflow-wrap: anywhere; }
</style>
