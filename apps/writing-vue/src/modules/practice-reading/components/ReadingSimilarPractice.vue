<template>
  <section class="similar-practice" data-reading-similar-practice>
    <button
      class="similar-practice__toggle"
      type="button"
      :aria-expanded="open"
      @click="toggle"
    >
      找一篇相似练习
    </button>
    <div v-if="open" class="similar-practice__content">
      <p v-if="state === 'loading'" role="status">正在查找本地练习…</p>
      <p v-else-if="state === 'error'" role="alert">
        相似练习暂时无法加载。
        <button class="btn-text" type="button" @click="load">重试</button>
      </p>
      <p v-else-if="state === 'stale'" role="status">这份材料的版本已变更，暂无匹配的相似练习。</p>
      <p v-else-if="state === 'unavailable' || state === 'no_match'" role="status">本地题库暂时没有可推荐的相似练习。</p>
      <template v-else-if="state === 'ready'">
        <p>根据两篇文章的原文用词匹配，选一篇继续练习。</p>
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
              <summary>对照原文片段</summary>
              <p v-if="item.sharedTerms.length">共同用词 {{ item.sharedTerms.join(' · ') }}</p>
              <blockquote><strong>本篇</strong> {{ item.sourceExcerpt }}</blockquote>
              <blockquote><strong>推荐篇</strong> {{ item.excerpt }}</blockquote>
            </details>
          </li>
        </ul>
      </template>
    </div>
  </section>
</template>

<script setup>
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
