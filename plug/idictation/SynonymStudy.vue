<template>
  <section aria-labelledby="idictation-synonym-heading">
    <div class="synonym-toolbar">
      <h2 id="idictation-synonym-heading">{{ t('providers.idictation.idictation-synonym-practice') }}</h2>
      <button class="btn btn-secondary" type="button" @click="$emit('close')">{{ t('providers.idictation.back-to-vocabulary') }}</button>
    </div>
    <div class="synonym-toolbar" role="group" :aria-label="t('providers.idictation.choose-a-synonym-chapter')">
      <select v-if="books.length" v-model="bookId" class="input" :aria-label="t('providers.idictation.synonym-vocabulary-book')" :disabled="busy" @change="loadChapters">
        <option value="">{{ t('providers.idictation.choose-a-book-2') }}</option>
        <option v-for="book in books" :key="book.id" :value="book.id">{{ book.title }}（{{ book.pairCount }} {{ t('providers.idictation.pairs') }}</option>
      </select>
      <select v-if="categories.length" v-model="chapterId" class="input" :aria-label="t('providers.idictation.synonym-chapter')" :disabled="busy" @change="loadChapter">
        <option value="">{{ t('providers.idictation.choose-a-chapter') }}</option>
        <optgroup v-for="category in categories" :key="category.id" :label="category.title">
          <option v-for="chapter in category.chapters" :key="chapter.id" :value="chapter.id">{{ chapter.title }}（{{ chapter.pairCount }} {{ t('providers.idictation.pairs') }}</option>
        </optgroup>
      </select>
      <button v-if="error" class="btn btn-secondary" type="button" @click="retry">{{ t('providers.idictation.retry') }}</button>
    </div>
    <p v-if="busy" class="section-meta" role="status">{{ t('providers.idictation.loading-synonyms') }}</p>
    <p v-else-if="error" class="section-meta" role="alert">{{ error }}</p>
    <p v-else-if="!books.length" class="section-meta" role="status">{{ t('providers.idictation.this-account-has-no-available-synonym-books') }}</p>
    <p v-else-if="bookId && !categories.some(category => category.chapters.length)" class="section-meta" role="status">{{ t('providers.idictation.this-book-has-no-available-chapters') }}</p>
    <p v-else-if="chapterId && !groups.some(group => group.pairs.length)" class="section-meta" role="status">{{ t('providers.idictation.this-chapter-has-no-word-pairs') }}</p>

    <button v-if="pairs.length && !matching" class="btn btn-primary" type="button" @click="matching = true">{{ t('vocabulary.synonym-match') }}</button>
    <SynonymMatch v-if="matching" :pairs="pairs" @close="matching = false" />
    <template v-else>
    <p v-if="groups.some(group => group.pairs.length)" class="section-meta">{{ t('providers.idictation.try-to-recall-the-synonym-first-then') }}</p>
    <template v-for="(group, index) in groups" :key="group.id + ':' + group.version">
      <section v-if="group.pairs.length">
        <h3>{{ t('providers.idictation.page') }} {{ index + 1 }} {{ t('providers.idictation.sets') }}</h3>
        <div class="list">
          <details v-for="pair in group.pairs" :key="pair.id" class="list-row synonym-pair">
            <summary class="heading-serif">{{ pair.left }}</summary>
            <p><strong>{{ pair.right }}</strong><span v-if="pair.meaning"> · {{ pair.meaning }}</span></p>
          </details>
        </div>
      </section>
    </template>
    </template>
  </section>
</template>

<script setup>
import { t } from '../../apps/writing-vue/src/i18n/index.js'
import { computed, onMounted, onUnmounted, ref } from 'vue'
import { idictation } from '@/api/idictation.js'
import SynonymMatch from '@/modules/vocabulary/components/SynonymMatch.vue'

defineEmits(['close'])
const books = ref([])
const categories = ref([])
const groups = ref([])
const matching = ref(false)
const pairs = computed(() => groups.value.flatMap(group => group.pairs).filter(pair =>
  pair.left.trim().toLowerCase() !== pair.right.trim().toLowerCase()))
const bookId = ref('')
const chapterId = ref('')
const busy = ref(false)
const error = ref('')
let mounted = true
let retry = loadBooks

async function run(action, request, apply) {
  if (busy.value) return
  busy.value = true
  error.value = ''
  retry = action
  try {
    const rows = await request()
    if (mounted) apply(rows)
  } catch (failure) {
    if (mounted) error.value = failure?.message || String(failure)
  } finally {
    if (mounted) busy.value = false
  }
}

function loadBooks() {
  return run(loadBooks, idictation.synonymBooks, rows => { books.value = rows })
}

function loadChapters() {
  matching.value = false
  const selected = bookId.value
  chapterId.value = ''
  categories.value = []
  groups.value = []
  error.value = ''
  if (selected) return run(loadChapters, () => idictation.synonymChapters(selected),
    rows => { categories.value = rows })
}

function loadChapter() {
  matching.value = false
  const selected = chapterId.value
  groups.value = []
  error.value = ''
  if (selected) return run(loadChapter, () => idictation.synonymChapter(selected),
    rows => { groups.value = rows })
}

onMounted(loadBooks)
onUnmounted(() => { mounted = false })
</script>

<style scoped>
.synonym-toolbar { display: flex; flex-wrap: wrap; align-items: center; gap: var(--anth-space-2); margin-block-end: var(--anth-space-3); }
.synonym-toolbar h2 { margin: 0 auto 0 0; }
.synonym-toolbar .input { width: auto; max-width: 100%; }
.synonym-pair { display: block; }
.synonym-pair summary { cursor: pointer; }
.synonym-pair p { margin: .5rem 0 0; }
</style>
