<template>
  <article class="co-answer" :class="`is-${message.status}`" :data-message-id="message.id">
    <header class="co-answer__head">
      <NinaSeal :name="name" :size="24" />
      <span class="co-answer__name">{{ name }}</span>
    </header>
    <ToolTrail :trail="message.toolTrail ?? []" />
    <MarkdownView v-if="message.content" :source="message.content" />
    <div v-if="message.status === 'cancelled'" class="co-answer__note">
      <p>{{ t('companion.cancelled') }}</p>
      <button v-if="retryable" class="btn btn-secondary btn-sm" type="button" @click="$emit('retry')">{{ t('companion.regenerate') }}</button>
    </div>
    <div v-if="message.status === 'failed'" class="co-answer__fail" role="alert">
      <p>{{ failureText }}</p>
      <button v-if="retryable" class="btn btn-secondary btn-sm" type="button" @click="$emit('retry')">{{ t('companion.retry') }}</button>
    </div>
    <AddedTasksCard
      v-if="message.scheduleEdits?.length || message.taskIds?.length"
      :edits="message.scheduleEdits ?? []"
      :ids="message.taskIds ?? []"
      :message-id="message.id"
      @update="emit('update', $event)"
    />
    <GoalEditCard v-if="message.goalEdit" :edit="message.goalEdit" :message-id="message.id" @update="emit('update', $event)" />
    <CoachMemoryCard
      v-if="memoryCard"
      variant="paper"
      :card="memoryCard"
      :name="name"
      @confirm="decideMemory('confirm')"
      @dismiss="decideMemory('dismiss')"
    />
    <CitationChips :citations="message.citations ?? []" @open="$emit('open-ref', $event)" />
    <footer v-if="message.status === 'completed'" class="co-answer__actions">
      <button class="co-act" type="button" @click="copy">{{ copied ? t('companion.copied') : t('companion.copy') }}</button>
      <button class="co-act" type="button" :aria-pressed="verdict === 'thumbs_up'" :disabled="!!verdict || feedbackBusy" :title="t('companion.helpful')" @click="rate('thumbs_up')">👍</button>
      <button class="co-act" type="button" :aria-pressed="verdict === 'thumbs_down'" :disabled="!!verdict || feedbackBusy" :title="t('companion.not-helpful')" @click="rate('thumbs_down')">👎</button>
      <span v-if="feedbackError" class="co-act__error" role="alert">{{ feedbackError }}</span>
    </footer>
  </article>
</template>

<script setup>
import { computed, ref } from 'vue'
import { t, formatUiError } from '@/i18n/index.js'
import { confirmCoachMemoryCard, dismissCoachMemoryCard, recordCoachFeedback } from '@/api/memory-repository.js'
import AddedTasksCard from './AddedTasksCard.vue'
import CitationChips from './CitationChips.vue'
import GoalEditCard from './GoalEditCard.vue'
import CoachMemoryCard from '../../coach-core/CoachMemoryCard.vue'
import MarkdownView from '../../coach-core/MarkdownView.vue'
import NinaSeal from './NinaSeal.vue'
import ToolTrail from './ToolTrail.vue'

const props = defineProps({
  message: { type: Object, required: true },
  name: { type: String, default: '' },
  canRetry: { type: Boolean, default: false }
})
const emit = defineEmits(['retry', 'open-ref', 'update'])

// A turn that already applied edits must not be re-run: edit_schedule is additive.
const retryable = computed(() => {
  const { scheduleEdits, taskIds, goalEdit } = props.message
  return props.canRetry && !scheduleEdits?.length && !taskIds?.length && !goalEdit
})
const copied = ref(false)
const verdict = computed(() => props.message.feedback)
const feedbackBusy = ref(false)
const feedbackError = ref('')
const memoryBusy = ref(false)
const memoryError = ref('')

const memoryCard = computed(() =>
  props.message.memoryCard && { ...props.message.memoryCard, busy: memoryBusy.value, error: memoryError.value }
)
const failureText = computed(() => props.message.error?.message || t('companion.send-failed'))

async function copy() {
  try {
    await navigator.clipboard.writeText(props.message.content)
    copied.value = true
    setTimeout(() => { copied.value = false }, 1500)
  } catch { /* clipboard denied: leave the button as is */ }
}

async function rate(kind) {
  feedbackBusy.value = true
  feedbackError.value = ''
  try {
    const record = await recordCoachFeedback(props.message.id, kind)
    if (record.feedbackKind === 'thumbs_up' || record.feedbackKind === 'thumbs_down') {
      emit('update', { feedback: record.feedbackKind })
    }
  } catch (error) {
    feedbackError.value = formatUiError(error, 'companion.feedback-failed')
  } finally {
    feedbackBusy.value = false
  }
}

// The card sits on the answer message; the host addresses it by (messageId, noteIndex 0).
async function decideMemory(decision) {
  const { id, text } = props.message.memoryCard
  memoryBusy.value = true
  memoryError.value = ''
  try {
    if (decision === 'confirm') await confirmCoachMemoryCard(props.message.id, 0, text)
    else await dismissCoachMemoryCard(props.message.id, 0)
    emit('update', { memoryCard: { id, text, state: decision === 'confirm' ? 'confirmed' : 'dismissed' } })
  } catch (error) {
    memoryError.value = formatUiError(error, 'companion.memory-failed')
  } finally {
    memoryBusy.value = false
  }
}
</script>
