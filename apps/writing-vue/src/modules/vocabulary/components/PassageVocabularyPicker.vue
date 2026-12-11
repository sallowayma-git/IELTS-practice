<template>
  <section class="passage-words">
    <div class="passage-words__actions">
      <button class="btn btn-secondary btn-sm" type="button" :disabled="busy" @click="findWords">
        {{ t('vocabulary.find-core-passage-words') }}
      </button>
      <button v-if="candidates.length" class="btn btn-primary btn-sm" type="button"
        :disabled="busy || !chosen.length" @click="save">
        {{ t('vocabulary.save-core-passage-words', { count: chosen.length }) }}
      </button>
    </div>
    <ul v-if="candidates.length">
      <li v-for="candidate in candidates" :key="candidate.word">
        <label>
          <input v-model="chosen" type="checkbox" :value="candidate.word" :disabled="busy">
          <strong lang="en">{{ candidate.word }}</strong> {{ candidate.meaning }}
        </label>
      </li>
    </ul>
    <p v-if="notice" class="section-meta" role="status">{{ notice }}</p>
    <p v-if="error" class="inline-message inline-message-error" role="alert">{{ error }}</p>
  </section>
</template>

<script setup>
import { ref } from 'vue'
import { formatUiError, t } from '@/i18n/index.js'
import { pickPassageWords } from '../readingVocabShelf.js'

const props = defineProps({
  getTexts: { type: Function, required: true },
  saveWords: { type: Function, required: true },
  excluded: { type: Set, default: () => new Set() }
})
const candidates = ref([])
const chosen = ref([])
const notice = ref('')
const error = ref('')
const busy = ref(false)

async function findWords() {
  if (busy.value) return
  busy.value = true
  notice.value = ''
  error.value = ''
  try {
    const { default: lexicon } = await import('../../../../../../assets/wordlists/ielts_core.json')
    candidates.value = pickPassageWords(props.getTexts(), lexicon, props.excluded)
    chosen.value = candidates.value.map(row => row.word)
    if (!candidates.value.length) notice.value = t('vocabulary.no-core-passage-words')
  } catch (failure) {
    error.value = formatUiError(failure, 'vocabulary.could-not-find-core-passage-words')
  } finally {
    busy.value = false
  }
}

async function save() {
  if (busy.value || !chosen.value.length) return
  const selected = new Set(chosen.value)
  const entries = candidates.value.filter(row => selected.has(row.word)).map(row => ({
    term: row.word, definition: row.meaning, phonetic: row.phonetic, freq: row.freq
  }))
  busy.value = true
  notice.value = ''
  error.value = ''
  try {
    await props.saveWords(entries)
    candidates.value = []
    chosen.value = []
    notice.value = t('vocabulary.core-passage-words-saved', { count: entries.length })
  } catch (failure) {
    error.value = formatUiError(failure, 'vocabulary.could-not-save-passage-words')
  } finally {
    busy.value = false
  }
}
</script>

<style scoped>
.passage-words { display: grid; gap: var(--anth-space-2); padding-block: var(--anth-space-2); }
.passage-words__actions { display: flex; flex-wrap: wrap; gap: var(--anth-space-2); }
.passage-words ul { display: grid; gap: var(--anth-space-2); list-style: none; margin: 0; padding: 0; }
.passage-words p { margin: 0; }
</style>
