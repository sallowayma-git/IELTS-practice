<template>
  <section class="similar-practice" data-reading-similar-practice>
    <button
      class="similar-practice__toggle"
      type="button"
      :aria-expanded="open"
      @click="toggle"
    >
      {{ t('reading.find-a-similar-passage') }}
    </button>
    <div v-if="open" class="similar-practice__content">
      <p v-if="state === 'loading'" class="similar-practice__hint" role="status">{{ t('reading.finding-local-passages') }}</p>
      <p v-else-if="state === 'error'" class="similar-practice__hint is-error" role="alert">
        {{ t('reading.similar-passages-are-temporarily-unavailable') }}
        <button class="btn-text" type="button" @click="load">{{ t('history.retry') }}</button>
      </p>
      <p v-else-if="state === 'stale'" class="similar-practice__hint" role="status">{{ t('reading.the-version-has-changed-no-matching') }}</p>
      <p v-else-if="state === 'unavailable' || state === 'no_match'" class="similar-practice__hint" role="status">{{ t('reading.the-local-library-has-no-similar') }}</p>
      <template v-else-if="state === 'ready'">
        <p class="similar-practice__hint">{{ t('reading.suggestions-use-shared-wording-from-the') }}</p>
        <ul>
          <li v-for="item in recommendations" :key="item.assetId">
            <router-link
              :to="{
                name: 'PracticeReading',
                params: { assetId: item.assetId },
                query: { focusSearch: item.locator, focusExcerpt: item.excerpt, focusRevision: item.revision }
              }"
              :data-similar-practice-asset="item.assetId"
            >
              {{ item.title }}
            </router-link>
            <details>
              <summary>{{ t('reading.compare-excerpts') }}</summary>
              <p v-if="item.sharedTerms.length">{{ t('reading.shared-words') }} {{ item.sharedTerms.join(' · ') }}</p>
              <blockquote><strong>{{ t('reading.this-passage') }}</strong> {{ item.sourceExcerpt }}</blockquote>
              <blockquote><strong>{{ t('reading.suggested-passage') }}</strong> {{ item.excerpt }}</blockquote>
            </details>
          </li>
        </ul>
      </template>
    </div>
  </section>
</template>

<script setup>
import { t } from '../../../i18n/index.js'
import { ref } from 'vue'
import { invokeCommand, unwrapCommandResponse } from '@/api/tauri-bridge.js'

const props = defineProps({
  attemptId: { type: String, required: true }
})
const open = ref(false)
const state = ref('idle')
const recommendations = ref([])

function toggle() {
  open.value = !open.value
  if (open.value && state.value === 'idle') void load()
}

async function load() {
  state.value = 'loading'
  try {
    const response = await invokeCommand('reading_get_similar_practice', { attemptId: props.attemptId })
    const result = unwrapCommandResponse(response, 'reading_get_similar_practice')
    recommendations.value = result.recommendations
    state.value = result.status
  } catch {
    state.value = 'error'
  }
}
</script>

<style scoped>
.similar-practice {
  margin-block-end: 0.9rem;
  padding: 0.55rem 0.75rem;
  border: 1px solid var(--unified-border, #8885);
  border-radius: 0.65rem;
}

.similar-practice__toggle {
  color: inherit;
  font: inherit;
  font-weight: 650;
  cursor: pointer;
  padding: 0.25rem;
  border: 0;
  background: transparent;
  text-decoration: underline;
  text-underline-offset: 0.22rem;
}

.similar-practice__hint {
  margin: 0.4rem 0;
  font-size: 0.9em;
  opacity: 0.8;
}

.similar-practice__hint.is-error {
  color: var(--incorrect, #b3261e);
  opacity: 1;
}

.similar-practice__content ul {
  padding-inline-start: 1.2rem;
}

.similar-practice__content li + li {
  margin-block-start: 0.65rem;
}

.similar-practice__content details {
  margin-block-start: 0.2rem;
}

.similar-practice__content summary {
  cursor: pointer;
}

.similar-practice__content blockquote {
  margin: 0.5rem 0;
  padding-inline-start: 0.55rem;
  border-inline-start: 2px solid var(--unified-border, #8887);
}
</style>
