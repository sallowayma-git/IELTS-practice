<template>
  <aside class="co-tasks" data-goal-card>
    <header class="co-tasks__head">
      <b :class="{ 'is-undone': undone }">{{ heading }}</b>
      <button v-if="canUndo" class="co-act" type="button" :disabled="busy" data-undo-goal @click="undo">{{ t('companion.edits-undo') }}</button>
    </header>
    <p v-if="error" class="co-tasks__gone" role="alert">{{ error }}</p>
  </aside>
</template>

<script setup>
// What an answer changed on the exam goal: the new target band and/or exam
// date, with one undo that puts the old values back.
import { computed, ref } from 'vue'
import { t, formatUiError } from '@/i18n/index.js'
import { undoGoal } from '@/api/companion-client.js'

const props = defineProps({
  edit: { type: Object, required: true },
  messageId: { type: String, default: '' }
})
const emit = defineEmits(['update'])
const busy = ref(false)
const error = ref('')
const undone = computed(() => props.edit.undo === 'undone')
const canUndo = computed(() => props.messageId && !undone.value)

const summary = computed(() => {
  const { targetBand, examDate } = props.edit.after
  return [
    targetBand == null ? '' : t('companion.goal-band', { band: Number(targetBand).toFixed(1) }),
    examDate ? t('companion.goal-exam', { date: examDate }) : ''
  ].filter(Boolean).join(' · ')
})
const heading = computed(() => (undone.value ? t('companion.goal-undone') : t('companion.goal-updated', { summary: summary.value })))

async function undo() {
  busy.value = true
  error.value = ''
  try {
    emit('update', { goalEdit: await undoGoal(props.messageId) })
  } catch (failure) {
    if (failure?.code === 'companion.goal_conflict') error.value = t('companion.goal-conflict')
    else if (failure?.code === 'companion.goal_expired') error.value = t('companion.goal-expired')
    else error.value = formatUiError(failure, 'companion.edits-undo-failed')
  } finally {
    busy.value = false
  }
}
</script>
