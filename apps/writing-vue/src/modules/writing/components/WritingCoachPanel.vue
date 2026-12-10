<template>
  <section class="result-section card writing-coach" aria-labelledby="writing-coach-heading">
    <div class="panel-header">
      <h2 id="writing-coach-heading">{{ t('writing.writing-coach') }}</h2>
      <button v-if="open" class="btn-text" type="button" @click="open = false">{{ t('writing.collapse') }}</button>
    </div>

    <template v-if="!open">
      <p class="writing-coach__intro">{{ t('writing.ask-about-your-essay-score-or-phrasing') }}</p>
      <button class="btn btn-secondary btn-sm" type="button" data-writing-coach-open @click="openPanel">
        {{ t('writing.start-conversation') }}
      </button>
    </template>

    <template v-else>
      <div v-if="loadError" class="writing-coach__error" role="alert">
        <span>{{ t('writing.could-not-connect-to-the-coach-try') }}</span>
        <button class="btn-text" type="button" @click="loadThread">{{ t('writing.retry') }}</button>
      </div>

      <div
        v-else
        ref="transcriptRef"
        class="writing-coach__messages"
        role="log"
        aria-live="polite"
        aria-relevant="additions text"
      >
        <p v-if="loading" class="writing-coach__status" role="status">{{ t('writing.connecting-to-the-coach') }}</p>
        <p v-else-if="!messages.length" class="writing-coach__empty">{{ t('writing.ask-about-the-score-structure-or-phrasing') }}</p>
        <div
          v-for="(message, index) in messages"
          :key="message.id || index"
          class="writing-coach__row"
          :class="{ 'is-user': isUser(message) }"
        >
          <span class="writing-coach__role">{{ isUser(message) ? t('writing.you') : t('writing.coach') }}</span>
          <p class="writing-coach__text">{{ messageText(message) }}</p>
          <ReadingCoachMemoryCard
            v-if="memoryCards[message.id]"
            :card="memoryCards[message.id]"
            @confirm="decideMemoryCard($event.messageId, $event.text)"
            @dismiss="decideMemoryCard($event.messageId)"
          />
        </div>
      </div>

      <div v-if="remembered" class="writing-coach__remembered">
        <span>{{ t('writing.remembered') }}{{ remembered.text }}</span>
        <button class="btn-text" type="button" data-writing-coach-forget @click="forgetRemembered">{{ t('writing.undo') }}</button>
      </div>
      <p v-if="forgetError" class="writing-coach__error" role="alert">{{ t('writing.could-not-undo-try-again-later') }}</p>

      <form class="writing-coach__composer" @submit.prevent="send">
        <textarea
          v-model="draft"
          class="textarea writing-coach__input"
          rows="2"
          :placeholder="t('writing.how-could-i-improve-my-conclusion')"
          :aria-label="t('writing.ask-the-writing-coach')"
          @keydown.enter.exact.prevent="onEnter"
        ></textarea>
        <button class="btn btn-primary btn-sm" type="submit" :disabled="sending || !canSend">
          {{ sending ? t('writing.sending') : t('writing.send') }}
        </button>
      </form>
      <p v-if="sendError" class="writing-coach__error" role="alert">{{ t('writing.could-not-send-the-message-try-again') }}</p>
    </template>
  </section>
</template>

<script setup>
import { t, formatUiError } from '../../../i18n/index.js'
import { computed, nextTick, ref } from 'vue'
import { practiceCoach } from '@/api/practice-client.js'
import { confirmCoachMemoryCard, dismissCoachMemoryCard } from '@/api/memory-repository.js'
import ReadingCoachMemoryCard from '@/modules/practice-reading/components/ReadingCoachMemoryCard.vue'
import { memoryCardViews, normalizeCoachTranscript } from '@/modules/practice-reading/useReadingCoach'

const props = defineProps({
  attemptId: { type: String, required: true },
  assetId: { type: String, default: null }
})

const open = ref(false)
const loaded = ref(false)
const loading = ref(false)
const loadError = ref('')
const messages = ref([])
const threadId = ref('')
const transcriptRef = ref(null)

const draft = ref('')
const sending = ref(false)
const sendError = ref('')
const remembered = ref(null)
const forgetError = ref('')

const memoryCardLocal = ref({})
const memoryCards = computed(() =>
  memoryCardViews(normalizeCoachTranscript(messages.value, messages.value.length), memoryCardLocal.value)
)

async function decideMemoryCard(messageId, text) {
  const card = memoryCards.value[messageId]
  if (!card || card.busy || card.state !== 'pending') return
  memoryCardLocal.value[messageId] = { status: 'saving' }
  try {
    if (text === undefined) {
      await dismissCoachMemoryCard(messageId, card.noteIndex)
      memoryCardLocal.value[messageId] = { status: 'dismissed' }
    } else {
      await confirmCoachMemoryCard(messageId, card.noteIndex, text)
      memoryCardLocal.value[messageId] = { status: 'confirmed', text }
    }
  } catch (error) {
    memoryCardLocal.value[messageId] = error?.code === 'memory_card.already_confirmed'
      ? { status: 'confirmed' }
      : { status: 'failed', error: formatUiError(error, 'writing.this-action-failed-try-again-later') }
  }
}

const canSend = computed(() => Boolean(draft.value.trim()))

function isUser(message) {
  return message?.role === 'user'
}

function messageText(message) {
  const content = String(message?.content || '').trim()
  if (content) return content
  const snapshot = message?.structuredPayload || message?.structured_payload
  return String(snapshot?.answer || snapshot?.message || '').trim()
}

function openPanel() {
  open.value = true
  if (!loaded.value) loadThread()
}

async function loadThread() {
  loading.value = true
  loadError.value = ''
  try {
    const result = await practiceCoach.listMessages('writing', props.attemptId, {
      assetId: props.assetId,
      kind: 'practice'
    })
    threadId.value = result.threadId
    messages.value = Array.isArray(result.messages) ? result.messages : []
    loaded.value = true
  } catch (error) {
    loadError.value = t('writing.could-not-connect-to-the-coach-try')
  } finally {
    loading.value = false
  }
}

function onEnter(event) {
  if (event?.isComposing) return
  send()
}

async function send() {
  const content = draft.value.trim()
  if (!content || sending.value) return
  sending.value = true
  sendError.value = ''
  try {
    const result = await practiceCoach.query('writing', {
      content,
      assetId: props.assetId,
      action: 'chat',
      surface: 'chat_widget',
      promptKind: 'freeform'
    }, props.attemptId)
    threadId.value = result.threadId || threadId.value
    const rows = Array.isArray(result.messages) ? result.messages : []
    messages.value = rows.length
      ? rows
      : [...messages.value, { id: `local-${Date.now()}`, role: 'assistant', content: result.answer || '' }]
    draft.value = ''
    applyRemembered(result.remembered)
    await nextTick()
    scrollToBottom()
  } catch (error) {
    sendError.value = t('writing.could-not-send-the-message-try-again')
  } finally {
    sending.value = false
  }
}

function applyRemembered(value) {
  const key = String(value?.key || '').trim()
  const text = String(value?.text || '').trim()
  if (!key || !text) return
  remembered.value = { key, text }
  forgetError.value = ''
}

async function forgetRemembered() {
  if (!remembered.value || !threadId.value) return
  forgetError.value = ''
  try {
    await practiceCoach.forgetPreference(threadId.value, remembered.value.key)
    remembered.value = null
  } catch (error) {
    forgetError.value = t('writing.could-not-undo-try-again-later')
  }
}

function scrollToBottom() {
  const el = transcriptRef.value
  if (el) el.scrollTop = el.scrollHeight
}
</script>

<style scoped>
.writing-coach__intro {
  margin: 0 0 var(--anth-space-3);
  color: var(--anth-ink-muted);
  font-size: var(--anth-text-small-size);
  line-height: var(--anth-text-small-line);
}

.writing-coach__messages {
  display: grid;
  gap: var(--anth-space-3);
  max-height: 320px;
  overflow-y: auto;
  padding-right: var(--anth-space-1);
}

.writing-coach__row {
  display: grid;
  gap: 2px;
  min-width: 0;
}

.writing-coach__role {
  color: var(--anth-ink-muted);
  font-size: var(--anth-text-small-size);
}

.writing-coach__text {
  margin: 0;
  color: var(--anth-ink-soft);
  font-family: var(--anth-font-serif);
  font-size: var(--anth-text-body-size);
  line-height: var(--anth-text-body-line);
  white-space: pre-wrap;
  overflow-wrap: anywhere;
}

.writing-coach__row.is-user .writing-coach__text {
  color: var(--anth-ink);
}

.writing-coach__empty,
.writing-coach__status {
  margin: 0;
  color: var(--anth-ink-muted);
  font-size: var(--anth-text-small-size);
  line-height: var(--anth-text-small-line);
}

.writing-coach__remembered {
  display: flex;
  align-items: center;
  gap: var(--anth-space-2);
  margin-top: var(--anth-space-3);
  padding: var(--anth-space-2) var(--anth-space-3);
  border: 1px solid var(--anth-rule);
  border-radius: var(--anth-radius-card);
  background: var(--anth-surface-sunken);
  color: var(--anth-ink-soft);
  font-size: var(--anth-text-small-size);
}

.writing-coach__remembered span {
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
}

.writing-coach__error {
  display: flex;
  align-items: center;
  gap: var(--anth-space-3);
  margin: var(--anth-space-2) 0 0;
  color: var(--anth-danger);
  font-size: var(--anth-text-small-size);
}

.writing-coach__composer {
  display: flex;
  align-items: flex-end;
  gap: var(--anth-space-3);
  margin-top: var(--anth-space-4);
}

.writing-coach__composer .writing-coach__input {
  flex: 1 1 auto;
  min-height: 64px;
  font-family: var(--anth-font-sans);
  font-size: var(--anth-text-small-size);
}

@media (max-width: 480px) {
  .writing-coach__composer {
    flex-direction: column;
    align-items: stretch;
  }

  .writing-coach__composer .btn {
    width: 100%;
  }
}
</style>
