<script setup>
import { onMounted, ref } from 'vue'
import { readHistory, readResults } from '@/api/expressions.js'
import { formatUiDate, t } from '@/i18n/index.js'
import { expressionLabel, expressionTitle } from './labels.js'

// Shown under the paraphrase screen's 记录 tab, and `standalone` as the history
// section, where the page supplies the title and the way into practice.
const props = defineProps({ latest: Object, standalone: Boolean })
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
  <div class="expression-reports">
    <h2 v-if="!standalone">{{ t('expressions.reports') }}</h2>
    <p v-if="loading" class="section-meta" role="status">{{ t('expressions.loading-history') }}</p>
    <p v-else-if="failed" class="inline-message inline-message-error" role="alert">{{ t('expressions.cannot-load-history') }} <button type="button" class="btn btn-secondary btn-sm" @click="load(requestedPage)">{{ t('common.retry') }}</button></p>
    <div v-else-if="!rows.length" class="empty-state">
      <p class="empty-state-desc">{{ t('expressions.no-history') }}</p>
      <RouterLink v-if="standalone" class="btn btn-secondary btn-sm empty-state-action" to="/vocabulary?mode=paraphrase">{{ t('expressions.start-from-records') }}</RouterLink>
    </div>
    <details v-for="row in rows" :key="row.key" class="card" :open="row.open" @toggle="toggle(row, $event)">
      <summary>{{ formatUiDate(row.time, { dateStyle: 'medium', timeStyle: 'short' }) }} · {{ expressionLabel('mode', row.mode) }} · {{ t('expressions.summary', row) }}</summary>
      <template v-if="row.open">
        <p v-if="row.loading" class="section-meta" role="status">{{ t('expressions.loading-results') }}</p>
        <p v-if="row.failed" role="alert">{{ t('expressions.cannot-load-results') }} <button type="button" class="btn btn-secondary btn-sm" @click="expand(row)">{{ t('common.retry') }}</button></p>
        <p v-for="result in row.results" :key="result.key">
          <span :class="result.correct ? 'correct' : 'incorrect'">{{ result.correct ? '✓' : '×' }}</span>
          {{ result.from }} → {{ result.to }} · {{ expressionTitle(result) }} {{ result.id }}
          <small v-if="!result.correct">{{ t('expressions.your-answer', { answer: result.value || t('expressions.unsure') }) }}</small>
        </p>
      </template>
    </details>
    <nav v-if="total > pageSize || page" class="expression-reports__pages">
      <button type="button" class="btn btn-secondary btn-sm" :disabled="loading || !page" @click="load(page - 1)">{{ t('expressions.previous') }}</button>
      <span class="section-meta">{{ page + 1 }} / {{ Math.ceil(total / pageSize) }}</span>
      <button type="button" class="btn btn-secondary btn-sm" :disabled="loading || (page + 1) * pageSize >= total" @click="load(page + 1)">{{ t('expressions.next') }}</button>
    </nav>
  </div>
</template>

<style scoped>
.expression-reports { display: grid; grid-template-columns: minmax(0, 1fr); gap: var(--anth-space-3); line-height: 1.6; overflow-wrap: anywhere; }
h2, p { margin: 0; }
summary { cursor: pointer; }
details p { margin-top: var(--anth-space-3); }
.expression-reports__pages { display: flex; flex-wrap: wrap; align-items: center; gap: var(--anth-space-3); }
.correct { color: var(--anth-success); }
.incorrect { color: var(--anth-danger); }
small { display: block; color: var(--anth-ink-muted); }
</style>
