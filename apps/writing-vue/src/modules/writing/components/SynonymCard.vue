<script setup>
import { t } from '../../../i18n/index.js'
import ExpressionLookup from '@/modules/vocabulary/components/ExpressionLookup.vue'
defineProps({
  item: { type: Object, required: true },
  cardId: { type: String, required: true },
  active: Boolean,
  saved: Boolean,
  saving: Boolean
})
const emit = defineEmits(['select', 'save'])
</script>

<template>
  <article :id="cardId" class="card synonym-card" :class="{ 'is-active': active }" tabindex="-1">
    <h3>
      <button type="button" class="btn btn-link term-link" lang="en" @click="emit('select', item)">
        {{ item.term }}
      </button>
    </h3>
    <p v-if="item.pos || item.gloss" class="t-small">
      <span v-if="item.pos && item.gloss">{{ item.pos }} · </span>
      {{ item.gloss || item.pos }}
    </p>
    <ul v-if="item.alternatives?.length" class="alternatives" lang="en">
      <li v-for="alternative in item.alternatives" :key="alternative" class="tag tag-neutral">{{ alternative }}</li>
    </ul>
    <ExpressionLookup :term="item.term" />
    <button type="button" class="btn btn-sm btn-secondary" :disabled="saved || saving" @click="emit('save', item)">
      {{ saved ? t('writing.added') : saving ? t('writing.adding') : t('writing.add-to-vocabulary') }}
    </button>
  </article>
</template>

<style scoped>
.synonym-card.is-active { border-color: var(--anth-accent); }
.synonym-card h3,
.synonym-card p { margin: 0; }
.term-link { padding: 0; }
.alternatives {
  display: flex;
  flex-wrap: wrap;
  gap: var(--anth-space-2);
  padding: 0;
  list-style: none;
}
.synonym-card > .btn { margin-block-start: var(--anth-space-2); }
</style>
