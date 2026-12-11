<template>
  <section class="card wordbook-story" aria-labelledby="wordbook-story-title">
    <header>
      <h3 id="wordbook-story-title">{{ t('vocabulary.word-story') }}</h3>
      <button class="btn btn-secondary" @click="emit('close')">{{ t('vocabulary.close') }}</button>
    </header>
    <p class="section-meta">{{ t('vocabulary.word-story-terms') }}</p>
    <ul>
      <li v-for="term in terms" :key="term">{{ term }}</li>
    </ul>
    <div class="wordbook-story__actions">
      <button class="btn btn-primary" :disabled="busy" @click="generate">{{ t(busy ? 'vocabulary.writing-story' : 'vocabulary.generate-story') }}</button>
      <button v-if="story" class="btn btn-secondary" @click="downloadTextFile('vocabulary-story.txt', story, 'text/plain;charset=utf-8')">
        {{ t('vocabulary.export-story') }}
      </button>
    </div>
    <p v-if="error" role="alert" class="inline-message inline-message-error">{{ error }}</p>
    <div v-if="story" class="wordbook-story__output" lang="en">{{ story }}</div>
  </section>
</template>

<script setup>
import { ref } from 'vue'
import { generateVocabularyStory } from '@/api/vocabulary-books.js'
import { formatUiError, t } from '@/i18n/index.js'
import { downloadTextFile } from '@/modules/history/export.js'

const props = defineProps({ terms: { type: Array, required: true } })
const emit = defineEmits(['close'])
const story = ref('')
const error = ref('')
const busy = ref(false)

async function generate() {
  if (busy.value) return
  busy.value = true
  error.value = ''
  try {
    story.value = await generateVocabularyStory(props.terms)
  } catch (failure) {
    error.value = formatUiError(failure, 'vocabulary.could-not-generate-story')
  } finally {
    busy.value = false
  }
}
</script>

<style scoped>
.wordbook-story { display: grid; gap: var(--anth-space-3); }
.wordbook-story :is(h3, p, ul) { margin: 0; }
.wordbook-story :is(header, ul, .wordbook-story__actions) { display: flex; gap: var(--anth-space-2); align-items: center; flex-wrap: wrap; }
.wordbook-story header { justify-content: space-between; }
.wordbook-story ul { padding: 0; list-style: none; }
.wordbook-story li { border: var(--border-width-thin) solid var(--border-ink); padding: 0.15rem 0.45rem; }
.wordbook-story__output { white-space: pre-wrap; overflow-wrap: anywhere; max-width: 70ch; }
</style>
