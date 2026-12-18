<template>
  <span class="scope-select">
    <select class="input" :value="value" :aria-label="t('vocabulary.choose-a-vocabulary-book-2')" :disabled="Boolean(lib.mutating)"
      @change="emit('choose', $event.target.value)">
      <option v-if="placeholder" value="">{{ placeholder }}</option>
      <optgroup :label="t('vocabulary.local-categories')">
        <option v-for="entry in local" :key="entry.id" :value="entry.id">{{ entry.title }}（{{ lib.listCounts[entry.id] }}）</option>
      </optgroup>
      <optgroup v-if="lib.namedLists.length" :label="t('vocabulary.my-word-lists')">
        <option v-for="list in lib.namedLists" :key="list.id" :value="list.id">{{ dictationListTitle(list) }}（{{ lib.listCounts[list.id] || 0 }}）</option>
      </optgroup>
      <optgroup v-if="builtin.length" label="内置阅读词汇书">
        <option v-for="book in builtin" :key="book.id" :value="'book:' + book.id">{{ book.title }}（{{ book.wordCount }}）</option>
      </optgroup>
      <optgroup v-if="synced.length" :label="t('vocabulary.synced-vocabulary-books')">
        <option v-for="book in synced" :key="book.id" :value="'book:' + book.id">{{ book.title }}（{{ book.wordCount }}）</option>
      </optgroup>
    </select>
    <select v-if="lib.bookId" class="input" :value="lib.unitId" :aria-label="t('vocabulary.choose-chapters')"
      :disabled="Boolean(lib.mutating)" @change="emit('unit', $event.target.value)">
      <option value="">{{ t('vocabulary.all-chapters') }}</option>
      <option v-for="unit in lib.units" :key="unit.id" :value="unit.id">{{ unit.title }}（{{ unit.wordCount }}）</option>
    </select>
  </span>
</template>

<script setup>
import { computed } from 'vue'
import { t } from '../../../i18n/index.js'
import { VOCAB_STUDY_LISTS } from '../vocabStudyLists.js'
import { dictationListTitle } from '../vocabDictationCore.js'

const props = defineProps({
  lib: { type: Object, required: true },
  // Shown while the current scope is not one of this select's options.
  placeholder: { type: String, default: '' },
  exclude: { type: Array, default: () => [] }
})
const emit = defineEmits(['choose', 'unit'])
const builtin = computed(() => props.lib.books.filter(book => book.provider === 'builtin-reading'))
const synced = computed(() => props.lib.books.filter(book => book.provider !== 'builtin-reading'))
const local = computed(() => VOCAB_STUDY_LISTS.filter(entry => !props.exclude.includes(entry.id)))
const value = computed(() => props.lib.viewScope || props.exclude.includes(props.lib.scope) ? '' : props.lib.scope)
</script>

<style scoped>
.scope-select { display: inline-flex; flex-wrap: wrap; gap: var(--anth-space-2); }
.scope-select .input { width: auto; max-width: 100%; }
</style>
