<template>
  <dialog ref="dialog" aria-labelledby="atlas-record-title" @close="$emit('close')">
    <header>
      <h2 id="atlas-record-title">{{ record.title }}</h2>
      <form method="dialog"><button autofocus>{{ t('common.close') }}</button></form>
    </header>
    <p>{{ record.subtitle }} · {{ formatOccurredAt(record.occurredAt) }} · {{ formatDuration(record.durationSec) }} · {{ record.score.display || '—' }}</p>
    <p v-if="failed" role="alert">{{ t('history.this-record-is-missing-information-needed') }}</p>
    <template v-else-if="attempt">
      <dl>
        <div v-for="row in attempt.answers" :key="row.questionId">
          <dt>{{ row.questionId }} {{ row.marked ? '★' : '' }}</dt>
          <dd>{{ Array.isArray(row.answer) ? row.answer.join(', ') : row.answer ?? '—' }}</dd>
          <dd>{{ row.isCorrect == null ? '—' : row.isCorrect ? '✓' : '✗' }}</dd>
        </div>
      </dl>
      <p class="notes">{{ attempt.contentText }}</p>
    </template>
    <p v-else role="status">…</p>
  </dialog>
</template>

<script setup>
import { onMounted, ref } from 'vue'
import { getHistoryDetail } from '@/api/history-repository.js'
import { t } from '@/i18n/index.js'
import { formatDuration, formatOccurredAt } from '../records.js'

const props = defineProps({ record: { type: Object, required: true } })
defineEmits(['close'])
const dialog = ref(null)
const attempt = ref(null)
const failed = ref(false)
onMounted(async () => {
  dialog.value.showModal()
  try {
    const { detail } = await getHistoryDetail(props.record.id)
    attempt.value = detail?.attempt
    failed.value = !attempt.value
  } catch {
    failed.value = true
  }
})
</script>

<style scoped>
dialog { width: min(36rem, 90vw); max-height: 80vh; margin: auto; border: none; border-radius: 16px; padding: 1.5rem; color: CanvasText; background: Canvas; overflow-wrap: anywhere; }
dialog::backdrop { background: rgb(0 0 0 / 35%); }
header, dl div { display: flex; align-items: center; justify-content: space-between; gap: 1rem; }
h2, dd { margin: 0; }
dl div { padding: .5rem 0; border-bottom: 1px solid #8884; }
dd:first-of-type { flex: 1; }
.notes { white-space: pre-wrap; }
</style>
