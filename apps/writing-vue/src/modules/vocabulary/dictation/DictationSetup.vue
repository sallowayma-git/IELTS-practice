<template>
  <div class="setup" data-dictation-setup>
    <div v-if="resumable" class="setup__resume" role="group" :aria-label="t('dictation.resume-title')">
      <p>{{ t('dictation.resume-prompt') }}</p>
      <div class="setup__actions">
        <button class="btn btn-primary" type="button" @click="$emit('resume')">{{ t('dictation.resume') }}</button>
        <button class="btn btn-secondary" type="button" @click="$emit('discard')">{{ t('dictation.restart') }}</button>
      </div>
    </div>

    <header class="setup__head">
      <h3 id="dictation-pools-title">{{ t('vocabulary.dictation-word-pool') }}</h3>
      <button class="btn btn-ghost btn-sm" type="button" @click="$emit('open-settings')">{{ t('dictation.settings') }}</button>
    </header>
    <ul class="setup__pools" aria-labelledby="dictation-pools-title">
      <li v-for="kind in POOL_KINDS" :key="kind">
        <button class="setup__pool" type="button" :data-dictation-pool="kind" aria-haspopup="dialog"
          :disabled="busy" @click="openPool(kind)">
          <DoodleIcon v-bind="POOL_ICONS[kind]" />
          <span class="setup__pool-copy">
            <strong>{{ t(poolLabelKey(kind)) }}</strong>
            <span>{{ kind === 'dictationMistakes' ? t('dictation.open-mistakes', { count: mistakeCount }) : t(`dictation.pool-${kind}-detail`) }}</span>
          </span>
          <DoodleIcon class="setup__arrow" name="right" tone="plain" />
        </button>
      </li>
    </ul>

    <dialog ref="dialog" class="setup__dialog" aria-labelledby="dictation-pool-title" @cancel="preventBusyClose">
      <form class="setup__form" @submit.prevent="start">
        <h3 id="dictation-pool-title">{{ t(poolLabelKey(pool)) }}</h3>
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

        <p v-if="error || startError" class="inline-message inline-message-error" role="alert">{{ error || startError }}</p>
        <div class="setup__actions setup__dialog-actions">
          <button class="btn btn-secondary" type="button" :disabled="busy" @click="dialog.close()">{{ t('dictation.cancel') }}</button>
          <button class="btn btn-primary" type="submit" :disabled="busy || (pool === 'lists' && !chosenLists.length)">{{ t('vocabulary.start-dictation') }}</button>
        </div>
      </form>
    </dialog>
  </div>
</template>

<script setup>
import { computed, nextTick, ref, watch } from 'vue'
import { t, formatUiError } from '../../../i18n/index.js'
import { listBookUnits } from '@/api/vocabulary-books.js'
import DoodleIcon from '@/components/DoodleIcon.vue'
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
  busy: { type: Boolean, default: false },
  startError: { type: String, default: '' }
})
const emit = defineEmits(['start', 'resume', 'discard', 'open-settings', 'configure', 'list-request-consumed'])
const POOL_ICONS = {
  listeningMistakes: { name: 'history', tone: 'sky' },
  dictationMistakes: { name: 'notebook', tone: 'pink' },
  favorites: { name: 'spark', tone: 'mustard' },
  lists: { name: 'browse', tone: 'olive' }
}
const { settings } = useDictationSettings()
const dialog = ref(null)
const pool = ref(POOL_KINDS[0])
const setupList = ref(null)
const minimum = ref(1)
const chosenLists = ref([])
const chapterBookId = ref('')
const loadedChapters = ref({})
const mode = ref(settings.value.mode)
const batchSize = ref(settings.value.batchSize)
const error = ref('')

watch([() => props.requestedList, dialog], ([list, element]) => {
  if (!list || !element) return
  setupList.value = list
  openPool('lists', list.id)
  emit('list-request-consumed', list)
})

const listOptions = computed(() => [...new Map([
  ...props.studyLists,
  ...props.books.map(book => ({ id: bookStudyListId(book.id), title: book.title })),
  ...[setupList.value].filter(Boolean)
].map(list => [list.id, list])).values()])

async function openPool(kind, listId = props.activeListId) {
  emit('configure')
  pool.value = kind
  minimum.value = 1
  chosenLists.value = listId ? [listId] : []
  chapterBookId.value = ''
  mode.value = settings.value.mode
  batchSize.value = settings.value.batchSize
  error.value = ''
  await nextTick()
  if (dialog.value && !dialog.value.open) dialog.value.showModal()
}

function preventBusyClose(event) {
  if (props.busy) event.preventDefault()
}

async function showChapters(bookId) {
  chapterBookId.value = bookId
  error.value = ''
  if (!bookId || loadedChapters.value[bookId]) return
  try {
    const units = await listBookUnits(bookId)
    loadedChapters.value[bookId] = units.map(unit => ({ id: bookStudyListId(bookId, unit.id), title: unit.title }))
  } catch (failure) {
    error.value = formatUiError(failure, 'vocabulary.could-not-load-dictation-progress')
  }
}

function start() {
  if (props.busy) return
  const listIds = pool.value === 'lists' ? [...chosenLists.value] : []
  emit('start', { spec: { kind: pool.value, minimum: minimum.value, listIds }, mode: mode.value, batchSize: batchSize.value })
}
</script>

<style scoped>
.setup, .setup__form { display: grid; gap: var(--anth-space-3); min-width: 0; }
.setup__head { display: flex; flex-wrap: wrap; justify-content: space-between; align-items: center; gap: var(--anth-space-2); }
.setup__head h3, .setup__form h3 { margin: 0; }
.setup__pools {
  display: grid;
  grid-template-columns: repeat(auto-fit, minmax(min(100%, 17rem), 1fr));
  gap: var(--anth-space-3);
  margin: 0;
  padding: 0;
  list-style: none;
}
.setup__pool {
  display: grid;
  grid-template-columns: auto minmax(0, 1fr) auto;
  align-items: center;
  gap: var(--anth-space-3);
  width: 100%;
  height: 100%;
  padding: var(--anth-space-4);
  border: 1px solid var(--anth-rule);
  border-radius: var(--anth-radius-card);
  background: var(--anth-surface-raised);
  color: var(--anth-ink);
  text-align: start;
  cursor: pointer;
  --doodle-size: 32px;
}
.setup__pool:hover:not(:disabled) { border-color: var(--anth-accent); }
.setup__pool-copy { display: grid; gap: var(--anth-space-1); }
.setup__pool-copy > span, .setup__arrow { color: var(--anth-ink-muted); font-size: var(--anth-text-small-size); }
.setup__arrow { --doodle-size: 18px; }
.setup__dialog {
  width: min(30rem, calc(100% - 2rem));
  max-height: calc(100% - 2rem);
  padding: var(--anth-space-5);
  border: 1px solid var(--anth-rule);
  border-radius: var(--anth-radius-card);
  background: var(--anth-surface-raised);
  color: var(--anth-ink);
  box-shadow: var(--anth-shadow-2);
}
.setup__dialog::backdrop { background: rgb(30 24 17 / 40%); }
.setup__lists { display: grid; gap: var(--anth-space-2); max-height: 14rem; overflow: auto; }
.setup__chapters { display: grid; gap: var(--anth-space-2); }
.setup__resume { display: grid; justify-self: start; gap: var(--anth-space-2); padding: var(--anth-space-3); border: 1px solid var(--anth-rule); border-radius: var(--anth-radius-card); background: var(--anth-surface-raised); }
.setup__resume p { margin: 0; }
.setup__actions { display: flex; flex-wrap: wrap; gap: var(--anth-space-2); }
.setup__dialog-actions { justify-content: flex-end; }
</style>
