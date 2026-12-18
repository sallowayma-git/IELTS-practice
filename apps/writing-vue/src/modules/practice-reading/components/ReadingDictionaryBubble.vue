<template>
  <!-- Review-mode dictionary lookup for a highlighted word (host-only). -->
  <div
    id="review-highlight-dictionary-bubble"
    class="review-highlight-dictionary-bubble"
    role="dialog"
    aria-live="polite"
    :style="{ left: `${bubble.left}px`, top: `${bubble.top}px` }"
  >
    <div class="vocab-bubble-head">
      <div>
        <h4 class="vocab-term">{{ bubble.term }}</h4>
        <div v-if="bubble.meta" class="vocab-meta">{{ bubble.meta }}</div>
      </div>
      <button class="vocab-close" type="button" :aria-label="t('history.close')" @click="$emit('close')">×</button>
    </div>
    <template v-if="bubble.parts.length">
      <div v-for="part in bubble.parts" :key="part.term + part.meaning" class="vocab-part">
        <div class="vocab-term vocab-part-term">{{ part.term }}</div>
        <div v-if="part.meta" class="vocab-meta">{{ part.meta }}</div>
        <div v-if="part.meaning" class="vocab-section">
          <div class="vocab-label">{{ t('reading.chinese-definition') }}</div>
          <div class="vocab-text">{{ part.meaning }}</div>
        </div>
        <div v-if="part.definition" class="vocab-section">
          <div class="vocab-label">{{ t('reading.english-definition') }}</div>
          <div class="vocab-text">{{ part.definition }}</div>
        </div>
        <div v-if="part.example" class="vocab-section">
          <div class="vocab-label">{{ t('reading.example-sentences') }}</div>
          <div class="vocab-text">{{ part.example }}</div>
        </div>
      </div>
    </template>
    <div v-else-if="bubble.meaning || !bubble.found" class="vocab-section">
      <div class="vocab-label">{{ bubble.found ? t('reading.definition') : t('reading.no-definition-found') }}</div>
      <div class="vocab-text">{{ bubble.meaning || t('reading.word-not-found-in-the-local') }}</div>
    </div>
    <div v-for="section in extraSections" :key="section.label" class="vocab-section">
      <div class="vocab-label">{{ section.label }}</div>
      <div class="vocab-text">{{ section.text }}</div>
    </div>
    <ExpressionLookup :term="bubble.term" />
    <div class="vocab-actions">
      <WordPronunciation :term="bubble.term" />
      <button class="vocab-add" type="button"
        :disabled="bubble.saving || (bubble.saved && !bubble.occurrenceSaved && !bubble.occurrenceUndo)" @click="$emit('save')">
        {{ bubble.saving ? t('reading.saving-2') : bubble.occurrenceSaved ? t('reading.remove-highlight') : bubble.occurrenceUndo ? t('reading.undo-removal') : bubble.saved ? t('reading.added') : t('reading.add-to-vocabulary') }}
      </button>
    </div>
    <p v-if="bubble.saveError" class="inline-message inline-message-error" role="alert">{{ bubble.saveError }}</p>
  </div>
</template>

<script setup>
import { t } from '../../../i18n/index.js'
import { computed } from 'vue'
import WordPronunciation from '@/modules/vocabulary/components/WordPronunciation.vue'
import ExpressionLookup from '@/modules/vocabulary/components/ExpressionLookup.vue'

const props = defineProps({
  bubble: { type: Object, required: true }
})

defineEmits(['close', 'save'])

const extraSections = computed(() => [
  { label: t('reading.english-definition'), text: props.bubble.definition },
  { label: t('reading.example-sentences'), text: props.bubble.example },
  { label: t('reading.source-2'), text: props.bubble.sourceLine }
].filter((section) => section.text))
</script>
