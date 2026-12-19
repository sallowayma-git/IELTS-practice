<script setup>
import { onMounted, ref } from 'vue'
import { readHistory, readResults } from '@/api/expressions.js'
import { formatUiDate, t } from '@/i18n/index.js'
import { expressionLabel, expressionTitle } from './labels.js'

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
  <button @click="$emit('close')">← {{ t('expressions.training') }}</button>
  <h1>{{ t('expressions.reports') }}</h1>
  <p v-if="loading" role="status">{{ t('expressions.loading-history') }}</p>
  <p v-else-if="failed" role="alert">{{ t('expressions.cannot-load-history') }} <button @click="load(requestedPage)">{{ t('common.retry') }}</button></p>
  <p v-else-if="!rows.length">{{ t('expressions.no-history') }}</p>
  <details v-for="row in rows" :key="row.key" class="sheet" :open="row.open" @toggle="toggle(row, $event)">
    <summary>{{ formatUiDate(row.time, { dateStyle: 'medium', timeStyle: 'short' }) }} · {{ expressionLabel('mode', row.mode) }} · {{ t('expressions.summary', row) }}</summary>
    <template v-if="row.open">
      <p v-if="row.loading" role="status">{{ t('expressions.loading-results') }}</p>
      <p v-if="row.failed" role="alert">{{ t('expressions.cannot-load-results') }} <button @click="expand(row)">{{ t('common.retry') }}</button></p>
      <p v-for="result in row.results" :key="result.key">
        <span :class="result.correct ? 'correct' : 'incorrect'">{{ result.correct ? '✓' : '×' }}</span>
        {{ result.from }} → {{ result.to }} · {{ expressionTitle(result) }} {{ result.id }}
        <small v-if="!result.correct">{{ t('expressions.your-answer', { answer: result.value || t('expressions.unsure') }) }}</small>
      </p>
    </template>
  </details>
  <nav v-if="total > pageSize || page" class="row">
    <button :disabled="loading || !page" @click="load(page - 1)">{{ t('expressions.previous') }}</button>
    {{ page + 1 }} / {{ Math.ceil(total / pageSize) }}
    <button :disabled="loading || (page + 1) * pageSize >= total" @click="load(page + 1)">{{ t('expressions.next') }}</button>
  </nav>
</template>

<style scoped>
summary { cursor: pointer; }
.correct { color: var(--anth-success); }
.incorrect { color: var(--anth-danger); }
small { display: block; color: var(--anth-ink-muted); }
</style>
