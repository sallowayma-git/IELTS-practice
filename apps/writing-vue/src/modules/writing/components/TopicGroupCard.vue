<script setup>
import { t } from '../../../i18n/index.js'
defineProps({
  item: { type: Object, required: true },
  cardId: { type: String, required: true },
  active: Boolean,
  activeChunkIndex: { type: Number, default: -1 },
  saved: Boolean,
  saving: Boolean
})
const emit = defineEmits(['select', 'save'])
</script>

<template>
  <article :id="cardId" class="card topic-card" :class="{ 'is-active': active }" tabindex="-1">
    <header class="topic-heading">
      <div>
        <h3>{{ item.labelZh }}</h3>
        <p class="t-small" lang="en">{{ item.labelEn }}</p>
      </div>
      <button type="button" class="btn btn-sm btn-secondary" :disabled="saved || saving" @click="emit('save', item)">
        {{ saved ? t('writing.added') : saving ? t('writing.adding') : t('writing.add-all-to-vocabulary') }}
      </button>
    </header>
    <ul class="topic-chunks">
      <li
        v-for="(chunk, index) in item.chunks"
        :key="chunk.text"
        :class="{ 'is-active-chunk': index === activeChunkIndex }"
      >
        <div class="chunk-heading">
          <button v-if="chunk.used" type="button" class="btn btn-link term-link" lang="en" @click="emit('select', chunk, index)">
            {{ chunk.text }}
          </button>
          <strong v-else lang="en">{{ chunk.text }}</strong>
          <span v-if="chunk.used" class="tag tag-success">{{ t('writing.used-in-the-essay') }}</span>
        </div>
        <p>{{ chunk.gloss }}</p>
        <p lang="en">{{ chunk.example }}</p>
        <p class="t-small">{{ chunk.exampleZh }}</p>
      </li>
    </ul>
  </article>
</template>

<style scoped>
.topic-card.is-active { border-color: var(--anth-accent); }
.topic-heading,
.chunk-heading {
  display: flex;
  flex-wrap: wrap;
  align-items: baseline;
  gap: var(--anth-space-2);
}
.topic-heading { justify-content: space-between; }
.topic-card h3,
.topic-card p { margin: 0; }
.topic-chunks {
  padding: 0;
  margin-block: var(--anth-space-3) 0;
  list-style: none;
}
.topic-chunks li {
  display: grid;
  gap: var(--anth-space-1);
  padding: var(--anth-space-2);
  border-top: 1px solid var(--anth-rule);
}
.topic-chunks .is-active-chunk { background: var(--anth-accent-soft); }
.term-link {
  padding: 0;
  text-align: start;
  white-space: normal;
}
</style>
