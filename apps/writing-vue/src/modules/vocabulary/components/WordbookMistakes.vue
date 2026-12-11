<template>
  <section class="card wordbook-mistakes" aria-labelledby="wordbook-mistakes-title">
    <header>
      <div>
        <h3 id="wordbook-mistakes-title" ref="heading" tabindex="-1">{{ t('vocabulary.wordbook-mistakes') }}</h3>
        <p class="section-meta">{{ title }}</p>
      </div>
      <button class="btn btn-secondary" @click="emit('close')">{{ t('vocabulary.close') }}</button>
    </header>
    <p v-if="loading" role="status">{{ t('vocabulary.loading-word-list') }}</p>
    <div v-else-if="error" role="alert" class="inline-message inline-message-error">
      {{ error }}
      <button class="btn btn-secondary" @click="load">{{ t('vocabulary.retry') }}</button>
    </div>
    <template v-else>
      <div class="wordbook-mistakes__controls">
        <label>{{ t('vocabulary.practice-mode') }}
          <select v-model="mode" class="input">
            <option v-for="[key, label] in modes" :key="key" :value="key">{{ t(label) }}</option>
          </select>
        </label>
        <label>{{ t('vocabulary.minimum-mistakes') }}
          <input v-model.number="minimum" class="input" type="number" min="0">
        </label>
        <button class="btn btn-primary" :disabled="!wrong.length" @click="emit('retry', mode, wrong.map(row => row.item))">
          {{ t(mode === 'review' ? 'vocabulary.review-mistakes-with-cards' : 'vocabulary.retry-missed-words') }}
        </button>
        <button class="btn btn-secondary" :disabled="!wrong.length" @click="exportMisses">{{ t('vocabulary.export-wordbook-mistakes') }}</button>
      </div>
      <p class="section-meta" role="status">{{ t('vocabulary.wordbook-accuracy', { correct: totals.correct, attempts: totals.attempts }) }}</p>
      <p v-if="!rows.length" role="status">{{ t('vocabulary.no-wordbook-mistakes') }}</p>
      <ul v-else class="list wordbook-mistakes__words">
        <li v-for="row in visible" :key="row.item.id" class="list-row">
          <div>
            <strong lang="en">{{ row.item.term }}</strong>
            <p v-if="row.item.definition">{{ row.item.definition }}</p>
          </div>
          <span>{{ t('vocabulary.wordbook-word-results', { wrong: row.attempts - row.correct, rate: rate(row) }) }}</span>
        </li>
      </ul>
      <nav v-if="pages > 1" class="wordbook-mistakes__controls" :aria-label="t('vocabulary.word-list-pagination')">
        <button class="btn btn-secondary" :disabled="page === 0" @click="page--">{{ t('vocabulary.previous') }}</button>
        <span>{{ page + 1 }} / {{ pages }}</span>
        <button class="btn btn-secondary" :disabled="page + 1 >= pages" @click="page++">{{ t('vocabulary.next') }}</button>
      </nav>
    </template>
  </section>
</template>

<script setup>
import { computed, onMounted, ref, watch } from 'vue'
import { loadWordbookAnswerSummary } from '@/api/vocabulary-books.js'
import { t, formatUiError, formatUiNumber } from '@/i18n/index.js'
import { downloadTextFile } from '@/modules/history/export.js'

const props = defineProps({
  title: { type: String, required: true },
  listId: { type: String, required: true },
  words: { type: Array, required: true }
})
const emit = defineEmits(['close', 'retry'])
const modes = [['dictation', 'vocabulary.dictation'], ['recognition', 'vocabulary.recognition-cards'], ['review', 'vocabulary.review']]
const PAGE_SIZE = 30
const heading = ref(null)
const summary = ref([])
const mode = ref('dictation')
const minimum = ref(1)
const loading = ref(true)
const error = ref('')
const page = ref(0)
const byId = computed(() => new Map(props.words.map(item => [item.id, item])))
const attempts = computed(() => summary.value.filter(row => row.mode === mode.value && byId.value.has(row.itemId)))
const totals = computed(() => attempts.value.reduce((total, row) => ({
  correct: total.correct + row.correct,
  attempts: total.attempts + row.attempts
}), { correct: 0, attempts: 0 }))
const rows = computed(() => attempts.value
  .filter(row => row.attempts - row.correct >= Math.max(0, minimum.value))
  .map(row => ({ ...row, item: byId.value.get(row.itemId) }))
  .sort((left, right) => (right.attempts - right.correct) - (left.attempts - left.correct)
    || left.item.term.localeCompare(right.item.term, 'en')))
const wrong = computed(() => rows.value.filter(row => row.attempts > row.correct))
const pages = computed(() => Math.ceil(rows.value.length / PAGE_SIZE))
const visible = computed(() => rows.value.slice(page.value * PAGE_SIZE, (page.value + 1) * PAGE_SIZE))
watch([mode, minimum], () => { page.value = 0 })

function rate(row) {
  return formatUiNumber(row.correct / row.attempts, { style: 'percent', maximumFractionDigits: 0 })
}

async function load() {
  loading.value = true
  error.value = ''
  try {
    summary.value = await loadWordbookAnswerSummary(props.listId === 'all' ? null : props.listId)
  } catch (failure) {
    error.value = formatUiError(failure, 'vocabulary.could-not-load-the-word-list-try')
  } finally {
    loading.value = false
  }
}

function exportMisses() {
  const lines = wrong.value.map(row => [row.item.term, row.item.definition]
    .map(value => String(value ?? '').replace(/[\t\r\n]+/g, ' ')).join('\t'))
  downloadTextFile('wordbook-mistakes.txt', lines.join('\n'), 'text/plain;charset=utf-8')
}
onMounted(() => { heading.value?.focus(); void load() })
</script>

<style scoped>
.wordbook-mistakes { display: grid; gap: var(--anth-space-3); }
.wordbook-mistakes :is(header, .wordbook-mistakes__controls) { display: flex; flex-wrap: wrap; gap: var(--anth-space-2); align-items: center; }
.wordbook-mistakes header { justify-content: space-between; }
.wordbook-mistakes :is(h3, p, ul) { margin: 0; }
.wordbook-mistakes ul { padding: 0; list-style: none; }
.wordbook-mistakes input { width: 5rem; }
</style>
