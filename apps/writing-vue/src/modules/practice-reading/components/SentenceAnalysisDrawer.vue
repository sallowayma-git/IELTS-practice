<template>
  <dialog ref="dialog" class="sentence-drawer" aria-labelledby="sentence-drawer-title" @close="$emit('close')">
    <header>
      <h2 id="sentence-drawer-title">句子解析</h2>
      <button type="button" class="btn-text" @click="dialog.close()">关闭</button>
    </header>
    <p v-if="loading" role="status">正在查找本地解析…</p>
    <template v-else>
      <nav v-if="hits.length > 1" aria-label="切换句子">
        <button v-for="(item, index) in hits" :key="item.sentenceId" type="button" class="btn-text"
          :aria-pressed="selected === index" @click="selected = index">第 {{ index + 1 }} 句</button>
      </nav>
      <p v-if="analysis" class="gist">{{ analysis.gist }}</p>
      <p class="sentence" lang="en">
        <SentenceInlineAnnotation v-if="analysis"
          :text="text" :children="children" :end="text.length"
          :active-node-id="activeNodeId" @activate="activeNodeId = $event"
        />
        <template v-else>{{ text }}</template>
      </p>
      <section v-if="analysis">
        <h3>结构树</h3>
        <SentenceTree :text="text" :gist="analysis.gist" :children="children"
          :active-node-id="activeNodeId" @activate="activeNodeId = $event"
        />
      </section>
      <p v-else>本地暂无这句的结构解析。</p>
      <section>
        <h3>本地词汇</h3>
        <p v-if="vocabularyLoading" role="status">正在查词…</p>
        <p v-else-if="!words.length">暂无可展示的词条。</p>
        <ul v-else class="words">
          <li v-for="word in words" :key="word.term">
            <div>
              <strong lang="en">{{ word.term }}</strong>
              <span v-if="word.phonetic"> /{{ word.phonetic }}/</span>
              <span class="difficulty">{{ word.difficulty }}</span>
            </div>
            <p>{{ word.definition }}</p>
            <button type="button" class="btn-text" :disabled="['saving', 'saved'].includes(saveStatus[word.term])"
              @click="save(word)">
              {{ { saved: '已加入生词本', saving: '正在保存…', failed: '保存失败，重试' }[saveStatus[word.term]] || '加入生词本' }}
            </button>
          </li>
        </ul>
      </section>
      <button type="button" class="ai-button" :disabled="!canAskCoach" @click="$emit('ask-coach', { text, analysis })">
        {{ analysis ? 'AI 深度讲解' : '用 AI 解析这句' }}
      </button>
      <p v-if="!canAskCoach">阅读教练当前不可用。</p>
    </template>
  </dialog>
</template>

<script setup>
import { computed, onMounted, reactive, ref, watch } from 'vue'
import SentenceInlineAnnotation from './SentenceInlineAnnotation.vue'
import SentenceTree from './SentenceTree.vue'
import { groupNodes, lookupSentenceAnalysis, sentenceVocabulary } from '../sentenceAnalysis'

const props = defineProps({
  examId: { type: String, required: true },
  selection: { type: Object, required: true },
  lookupWord: { type: Function, required: true },
  saveWord: { type: Function, required: true },
  canAskCoach: { type: Boolean, default: false }
})
defineEmits(['close', 'ask-coach'])

const dialog = ref(null)
const loading = ref(true)
const hits = ref([])
const selected = ref(0)
const activeNodeId = ref(null)
const words = ref([])
const vocabularyLoading = ref(false)
const saveStatus = reactive({})
const hit = computed(() => hits.value[selected.value])
const analysis = computed(() => hit.value?.analysis)
const text = computed(() => hit.value?.text || props.selection.text)
const children = computed(() => groupNodes(analysis.value?.nodes || []))

onMounted(async () => {
  dialog.value.showModal()
  try {
    const result = await lookupSentenceAnalysis(props.examId, props.selection)
    hits.value = result.hits || []
  } catch (error) {
    console.warn('sentence analysis lookup failed', error)
  } finally {
    loading.value = false
  }
})

watch([text, loading, selected], async ([sentence, pending], _, onCleanup) => {
  let current = true
  onCleanup(() => { current = false })
  activeNodeId.value = null
  if (pending) return
  words.value = []
  vocabularyLoading.value = true
  try {
    const entries = await sentenceVocabulary(sentence, props.lookupWord)
    if (current) words.value = entries
  } finally {
    if (current) vocabularyLoading.value = false
  }
})

async function save(word) {
  saveStatus[word.term] = 'saving'
  saveStatus[word.term] = await props.saveWord(word) ? 'saved' : 'failed'
}
</script>

<style scoped>
.sentence-drawer {
  position: fixed; inset: 0 0 0 auto; margin: 0; box-sizing: border-box;
  width: min(34rem, 100vw); max-width: 100vw; height: 100%; max-height: 100%;
  padding: 1.25rem; overflow-y: auto; overscroll-behavior: contain;
  background: var(--anth-surface); color: var(--anth-ink);
  border: 0; border-inline-start: 1px solid var(--anth-rule);
  font: var(--anth-text-base)/1.55 var(--anth-font-sans);
}
.sentence-drawer::backdrop { background: var(--anth-scrim); }
header { display: flex; justify-content: space-between; align-items: center; }
h2, h3, .gist, .sentence { font-family: var(--anth-font-serif); }
h2 { margin: 0; }
h3 { margin: 1.2rem 0 .5rem; }
nav { display: flex; gap: .5rem; margin-top: .6rem; }
nav [aria-pressed="true"] { color: var(--anth-accent-strong); text-decoration: underline; }
.gist { color: var(--anth-ink-soft); }
.sentence { padding: .85rem; border: 1px solid var(--anth-rule); background: var(--anth-surface-raised); font-size: var(--anth-text-md); }
.words { list-style: none; margin: 0; padding: 0; }
.words li { padding: .6rem 0; border-bottom: 1px solid var(--anth-rule); }
.words p { white-space: pre-line; margin: .2rem 0; }
.difficulty { display: inline-block; margin-inline-start: .4rem; padding: 0 .5rem; border-radius: 999px; background: var(--anth-surface-sunken); font-size: var(--anth-text-xs); }
.ai-button { margin-top: 1rem; padding: .55rem .8rem; border: 0; border-radius: var(--anth-radius-md); background: var(--anth-accent-strong); color: var(--anth-accent-contrast); cursor: pointer; }
.ai-button:disabled { opacity: .55; cursor: default; }
</style>
