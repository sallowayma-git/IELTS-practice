<template>
  <div class="setup" data-dictation-setup>
    <div v-if="resumable" class="setup__resume" role="group" :aria-label="t('dictation.resume-title')">
      <p>{{ t('dictation.resume-prompt') }}</p>
      <div class="setup__actions">
        <button class="btn btn-primary" type="button" @click="$emit('resume')">{{ t('dictation.resume') }}</button>
        <button class="btn btn-secondary" type="button" @click="$emit('discard')">{{ t('dictation.restart') }}</button>
      </div>
    </div>

    <form class="setup__form" @submit.prevent="start">
      <label class="field">
        <span class="field-label">{{ t('vocabulary.dictation-word-pool') }}</span>
        <select v-model="pool" class="select">
          <option v-for="kind in POOL_KINDS" :key="kind" :value="kind">{{ t(poolLabelKey(kind)) }}</option>
        </select>
      </label>
      <p class="section-meta">{{ t('dictation.open-mistakes', { count: mistakeCount }) }}</p>

      <fieldset v-if="pool === 'lists'" class="setup__lists">
        <legend>{{ t('vocabulary.choose-word-lists') }}</legend>
        <label v-for="list in listOptions" :key="list.id">
          <input v-model="chosenLists" type="checkbox" :value="list.id"> {{ dictationListTitle(list) }}
        </label>
      </fieldset>
      <div v-if="pool === 'lists' && books.length" class="setup__chapters">
        <label class="field">
          <span class="field-label">{{ t('vocabulary.view-book-chapters') }}</span>
          <select class="select" :value="chapterBookId" @change="showChapters($event.target.value)">
            <option value="">{{ t('vocabulary.choose-a-vocabulary-book') }}</option>
            <option v-for="book in books" :key="book.id" :value="book.id">{{ book.title }}</option>
          </select>
        </label>
        <fieldset v-if="chapterBookId && loadedChapters[chapterBookId]?.length" class="setup__lists">
          <legend>{{ t('vocabulary.choose-chapters') }}</legend>
          <label v-for="chapter in loadedChapters[chapterBookId]" :key="chapter.id">
            <input v-model="chosenLists" type="checkbox" :value="chapter.id"> {{ chapter.title }}
          </label>
        </fieldset>
        <p v-else-if="chapterBookId && loadedChapters[chapterBookId]" class="section-meta">{{ t('vocabulary.this-vocabulary-book-has-no-separate-chapters') }}</p>
      </div>
      <label v-if="pool === 'dictationMistakes'" class="field">
        <span class="field-label">{{ t('vocabulary.misspelled-at-least') }}</span>
        <select v-model.number="minimum" class="select">
          <option v-for="count in [1, 2, 3]" :key="count" :value="count">{{ count }} {{ t('vocabulary.times') }}</option>
        </select>
      </label>

      <label class="field">
        <span class="field-label">{{ t('dictation.mode-label') }}</span>
        <select v-model="mode" class="select">
          <option v-for="id in DICTATION_MODES" :key="id" :value="id">{{ t(MODE_LABEL_KEYS[id]) }}</option>
        </select>
      </label>
      <label class="field">
        <span class="field-label">{{ t('dictation.batch-size') }}</span>
        <select v-model.number="batchSize" class="select">
          <option v-for="size in BATCH_SIZES" :key="size" :value="size">{{ size ? t('dictation.batch-count', { count: size }) : t('dictation.batch-all') }}</option>
        </select>
      </label>

      <p v-if="error" class="inline-message inline-message-error" role="alert">{{ error }}</p>
      <div class="setup__actions">
        <button class="btn btn-primary" type="submit" :disabled="busy || (pool === 'lists' && !chosenLists.length)">{{ t('vocabulary.start-dictation') }}</button>
        <button class="btn btn-ghost" type="button" @click="$emit('open-settings')">{{ t('dictation.settings') }}</button>
      </div>
    </form>
  </div>
</template>

<script setup>
import { computed, ref, watch } from 'vue'
import { t, formatUiError } from '../../../i18n/index.js'
import { listBookUnits } from '@/api/vocabulary-books.js'
import { bookStudyListId } from '../vocabStudyLists.js'
import { dictationListTitle } from '../vocabDictationCore.js'
import { MODE_LABEL_KEYS } from './dictationModes.js'
import { POOL_KINDS, poolLabelKey } from './dictationPools.js'
import { BATCH_SIZES, DICTATION_MODES, useDictationSettings } from './dictationSettings.js'

const props = defineProps({
  studyLists: { type: Array, required: true },
  activeListId: { type: String, required: true },
  requestedList: { type: Object, default: null },
  books: { type: Array, default: () => [] },
  mistakeCount: { type: Number, default: 0 },
  resumable: { type: Boolean, default: false },
  busy: { type: Boolean, default: false }
})
const emit = defineEmits(['start', 'resume', 'discard', 'open-settings'])
const { settings } = useDictationSettings()
const pool = ref(props.requestedList ? 'lists' : 'listeningMistakes')
const minimum = ref(1)
const chosenLists = ref([props.requestedList?.id || props.activeListId])
const chapterBookId = ref('')
const loadedChapters = ref({})
const mode = ref(settings.value.mode)
const batchSize = ref(settings.value.batchSize)
const error = ref('')

watch(settings, (value) => { mode.value = value.mode; batchSize.value = value.batchSize })

const listOptions = computed(() => [...new Map([
  ...props.studyLists,
  ...props.books.map(book => ({ id: bookStudyListId(book.id), title: book.title })),
  ...[props.requestedList].filter(Boolean)
].map(list => [list.id, list])).values()])

async function showChapters(bookId) {
  chapterBookId.value = bookId
  if (!bookId || loadedChapters.value[bookId]) return
  try {
    const units = await listBookUnits(bookId)
    loadedChapters.value[bookId] = units.map(unit => ({ id: bookStudyListId(bookId, unit.id), title: unit.title }))
  } catch (failure) {
    error.value = formatUiError(failure, 'vocabulary.could-not-load-dictation-progress')
  }
}

function start() {
  const listIds = pool.value === 'lists' ? [...chosenLists.value] : []
  emit('start', { spec: { kind: pool.value, minimum: minimum.value, listIds }, mode: mode.value, batchSize: batchSize.value })
}
</script>

<style scoped>
.setup, .setup__form { display: grid; gap: var(--anth-space-3); justify-items: start; }
.setup__form .field, .setup__chapters, .setup__lists { width: min(100%, 28rem); }
.setup__lists { display: grid; gap: var(--anth-space-2); max-height: 14rem; overflow: auto; }
.setup__chapters { display: grid; gap: var(--anth-space-2); }
.setup__resume { display: grid; gap: var(--anth-space-2); padding: var(--anth-space-3); border: 1px solid var(--anth-rule); border-radius: var(--anth-radius-card); background: var(--anth-surface-raised); }
.setup__resume p { margin: 0; }
.setup__actions { display: flex; flex-wrap: wrap; gap: var(--anth-space-2); }
</style>
