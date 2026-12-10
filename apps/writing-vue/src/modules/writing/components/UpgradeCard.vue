<script setup>
import { t } from '../../../i18n/index.js'
import { computed } from 'vue'

const props = defineProps({
  item: { type: Object, required: true },
  cardId: { type: String, required: true },
  active: Boolean,
  saved: Boolean,
  saving: Boolean
})
const emit = defineEmits(['select', 'save'])
const sentenceEdit = computed(() => {
  const { sentence, sentenceStart, start, end } = props.item
  if (typeof sentence !== 'string' || ![sentenceStart, start, end].every(Number.isSafeInteger)) return null
  const from = start - sentenceStart
  const to = end - sentenceStart
  if (from < 0 || from >= to || to > sentence.length) return null
  return {
    before: sentence.slice(0, from),
    replaced: sentence.slice(from, to),
    after: sentence.slice(to)
  }
})
</script>

<template>
  <article :id="cardId" class="card upgrade-card" :class="{ 'is-active': active }" tabindex="-1">
    <h3>
      <button type="button" class="btn btn-link term-link" lang="en" @click="emit('select', item)">
        {{ item.source }} → {{ item.target }}
      </button>
    </h3>
    <p v-if="sentenceEdit" class="sentence-edit" lang="en">{{ sentenceEdit.before }}<del>{{ sentenceEdit.replaced }}</del> <ins>{{ item.target }}</ins>{{ sentenceEdit.after }}</p>
    <p v-else-if="item.sentence" lang="en">{{ item.sentence }}</p>
    <p v-if="item.example" lang="en">{{ item.example }}</p>
    <p v-if="item.reason">{{ item.reason }}</p>
    <ul v-if="item.collocations?.length" class="collocations" lang="en">
      <li v-for="collocation in item.collocations" :key="collocation" class="tag tag-neutral">{{ collocation }}</li>
    </ul>
    <button type="button" class="btn btn-sm btn-secondary" :disabled="saved || saving" @click="emit('save', item)">
      {{ saved ? t('writing.added') : saving ? t('writing.adding') : t('writing.add-to-vocabulary') }}
    </button>
  </article>
</template>

<style scoped>
.upgrade-card.is-active { border-color: var(--anth-accent); }
.upgrade-card h3 { margin: 0; }
.upgrade-card p { margin-block: var(--anth-space-2); }
.term-link {
  padding: 0;
  text-align: start;
  white-space: normal;
}
.sentence-edit del { color: var(--anth-danger); }
.sentence-edit ins { color: var(--anth-success); }
.collocations {
  display: flex;
  flex-wrap: wrap;
  gap: var(--anth-space-2);
  padding: 0;
  list-style: none;
}
</style>
