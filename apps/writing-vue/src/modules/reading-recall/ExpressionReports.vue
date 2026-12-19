<script setup>
import { onMounted, ref } from 'vue'
import { readHistory, readResults } from '@/api/expressions.js'
import { formatUiDate } from '@/i18n/index.js'

const props = defineProps({ latest: Object })
defineEmits(['close'])
const pageSize = 20
const page = ref(0)
const total = ref(0)
const rows = ref([])
const loading = ref(true)
const failed = ref(false)
let requestedPage = 0

async function load(next) {
  requestedPage = next
  loading.value = true
  failed.value = false
  try {
    const history = await readHistory(pageSize, next * pageSize)
    total.value = history.total
    rows.value = history.items
    page.value = next
  } catch {
    failed.value = true
  } finally {
    loading.value = false
  }
  // A just-completed round is already in memory, even if saving or reading
  // the heading failed. All other rows stay collapsed until requested.
  if (props.latest && !page.value) {
    const key = 'round:' + props.latest.id
    const recent = { ...props.latest, key, answered: props.latest.results.length, open: true }
    rows.value = [recent, ...rows.value.filter(row => row.key !== key)]
  }
}

async function expand(row) {
  if (row.loading || row.results) return
  row.loading = true
  row.failed = false
  try {
    row.results = await readResults(row.key)
  } catch {
    row.failed = true
  } finally {
    row.loading = false
  }
}

function toggle(row, event) {
  row.open = event.currentTarget.open
  if (row.open) expand(row)
}

onMounted(() => load(0))
</script>

<template>
  <button @click="$emit('close')">← 返回训练</button>
  <h1>专项训练记录</h1>
  <p v-if="loading" role="status">正在读取训练记录…</p>
  <p v-else-if="failed" role="alert">无法读取训练记录。<button @click="load(requestedPage)">重试</button></p>
  <p v-else-if="!rows.length">完成训练后，这里会显示每轮作答和错题。</p>
  <details v-for="row in rows" :key="row.key" class="sheet" :open="row.open" @toggle="toggle(row, $event)">
    <summary>{{ formatUiDate(row.time, { dateStyle: 'medium', timeStyle: 'short' }) }} · {{ row.mode }} · 答对 {{ row.hits }} / {{ row.total }} · 已答 {{ row.answered }} · {{ row.elapsed }} 秒</summary>
    <template v-if="row.open">
      <p v-if="row.loading" role="status">正在读取作答…</p>
      <p v-if="row.failed" role="alert">无法读取本轮作答。<button @click="expand(row)">重试</button></p>
      <p v-for="result in row.results" :key="result.key">
        {{ result.correct ? '✓' : '×' }} {{ result.from }} → {{ result.to }} · {{ result.title }} {{ result.id }}
        <small v-if="!result.correct">　你的选择　{{ result.value || '不确定' }}</small>
      </p>
    </template>
  </details>
  <nav v-if="total > pageSize || page" class="row">
    <button :disabled="loading || !page" @click="load(page - 1)">上一页</button>
    {{ page + 1 }} / {{ Math.ceil(total / pageSize) }}
    <button :disabled="loading || (page + 1) * pageSize >= total" @click="load(page + 1)">下一页</button>
  </nav>
</template>
