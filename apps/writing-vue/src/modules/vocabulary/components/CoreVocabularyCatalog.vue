<template>
  <section class="card core-vocabulary" aria-labelledby="core-vocabulary-title">
    <header class="core-vocabulary__heading">
      <h2 id="core-vocabulary-title">IELTS 核心词库</h2>
      <button class="btn btn-ghost btn-sm" type="button" @click="$emit('close')">返回生词本</button>
    </header>
    <input v-model="query" class="input" type="search" aria-label="搜索核心词库" placeholder="搜索单词或释义" @input="page = 0">
    <p v-if="loading" role="status">正在读取本地词库…</p>
    <p v-else-if="loadError" role="alert">{{ loadError }}</p>
    <p v-else-if="!matches.length" role="status">没有匹配的单词。</p>
    <p v-if="notice" role="status">{{ notice }}</p>
    <div class="list">
      <article v-for="item in visible" :key="item.word" class="list-row">
        <div class="list-row-main">
          <strong>{{ item.word }}</strong>
          <p>{{ item.meaning }}</p>
          <p v-if="item.example" class="field-help">{{ item.example }}</p>
        </div>
        <div class="list-row-trail">
          <WordPronunciation :term="item.word" />
          <button class="btn btn-secondary btn-sm" type="button" :disabled="saved.has(item.word.toLowerCase()) || busy.has(item.word)"
            @click="save(item)">{{ saved.has(item.word.toLowerCase()) ? '已加入' : '加入生词本' }}</button>
        </div>
      </article>
    </div>
    <nav v-if="pages > 1" class="core-vocabulary__heading" aria-label="核心词库分页">
      <button class="btn btn-secondary btn-sm" :disabled="page === 0" @click="page--">上一页</button>
      <span>{{ page + 1 }} / {{ pages }}</span>
      <button class="btn btn-secondary btn-sm" :disabled="page + 1 >= pages" @click="page++">下一页</button>
    </nav>
  </section>
</template>

<script setup>
import { computed, onMounted, ref, shallowRef } from 'vue'
import { upsertVocab } from '@/api/enrichment-repository.js'
import WordPronunciation from './WordPronunciation.vue'

const props = defineProps({ personal: { type: Array, required: true } })
const emit = defineEmits(['close'])
const rows = shallowRef([])
const page = ref(0)
const pageSize = 24
const query = ref('')
const loading = ref(true)
const loadError = ref('')
const notice = ref('')
const added = ref(new Set())
const busy = ref(new Set())
const saved = computed(() => new Set([...props.personal.map(item => item.normalizedTerm || item.term.toLowerCase()), ...added.value]))
const matches = computed(() => {
  const term = query.value.trim().toLowerCase()
  return term ? rows.value.filter(item => item.word.toLowerCase().includes(term) || item.meaning.includes(term)) : rows.value
})
const pages = computed(() => Math.ceil(matches.value.length / pageSize))
const visible = computed(() => matches.value.slice(page.value * pageSize, (page.value + 1) * pageSize))

onMounted(async () => {
  try {
    const { default: items } = await import('../../../../../../assets/wordlists/ielts_core.json')
    rows.value = [...new Map(items.map(item => [item.word.toLowerCase(), item])).values()]
  } catch {
    loadError.value = '暂时无法读取本地词库。'
  } finally {
    loading.value = false
  }
})

async function save(item) {
  busy.value.add(item.word)
  notice.value = ''
  try {
    await upsertVocab({ term: item.word, definition: item.meaning, example: item.example, tags: ['ielts-core'] })
    added.value.add(item.word.toLowerCase())
    notice.value = `已将 ${item.word} 加入生词本。`
  } catch {
    notice.value = '暂时无法保存，稍后可以重试。'
  } finally {
    busy.value.delete(item.word)
  }
}
</script>

<style scoped>
.core-vocabulary {
  display: grid;
  gap: var(--anth-space-4);
}

.core-vocabulary__heading {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  justify-content: space-between;
  gap: var(--anth-space-3);
}

.core-vocabulary :is(h2, p) { margin: 0; }
</style>
