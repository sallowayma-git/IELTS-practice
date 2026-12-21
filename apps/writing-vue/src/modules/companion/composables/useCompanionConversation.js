import { computed, ref, shallowRef } from 'vue'
import { formatUiError } from '@/i18n/index.js'
import { cancel, getThread, newClientRequestId, send as sendTurn } from '@/api/companion-client.js'
import { applyStreamEvent, emptyDraft } from '../stream.js'

const PAGE_SIZE = 40
export const AI_NOT_CONFIGURED = 'companion.ai_not_configured'

const failure = (error) => ({
  code: error?.code || '',
  message: formatUiError(error, 'companion.send-failed'),
  retryable: error?.retryable !== false
})

/**
 * One open conversation: persisted messages, the streaming draft, and the
 * turn lifecycle (send / cancel / retry). `hooks.onThread` receives every
 * thread summary the backend pushes so the sidebar stays in step.
 */
export function useCompanionConversation(hooks = {}) {
  const thread = shallowRef(null)
  const messages = ref([])
  const hasMore = ref(false)
  const loading = ref(false)
  const loadError = ref('')
  const sending = ref(false)
  const draft = ref(null)
  // Keep the original request until we can account for its reply.
  const orphan = shallowRef(null)
  let activeAttempt = null
  let opened = 0

  const readOnly = computed(() => thread.value?.kind === 'practice')
  const sendBlocked = computed(() => loading.value || readOnly.value || (!thread.value && Boolean(loadError.value)))
  const notConfigured = computed(() => orphan.value?.error.code === AI_NOT_CONFIGURED)

  function reset() {
    thread.value = null
    messages.value = []
    hasMore.value = false
    loadError.value = ''
    orphan.value = null
    draft.value = null
  }

  async function open(threadId) {
    if (sending.value) return
    const mine = ++opened
    reset()
    loading.value = true
    try {
      const detail = await getThread(threadId, { limit: PAGE_SIZE })
      if (mine !== opened) return
      thread.value = detail.thread
      messages.value = detail.messages
      hasMore.value = detail.hasMore
    } catch (error) {
      if (mine === opened) loadError.value = formatUiError(error, 'companion.thread-failed')
    } finally {
      if (mine === opened) loading.value = false
    }
  }

  function startNew() {
    if (sending.value) return
    opened += 1
    reset()
    loading.value = false
  }

  async function loadOlder() {
    const first = messages.value.find((message) => !message.local)
    const threadId = thread.value?.id
    if (!hasMore.value || loading.value || !threadId || !first) return
    const mine = opened
    const isCurrent = () => mine === opened && threadId === thread.value?.id
    loading.value = true
    try {
      const page = await getThread(threadId, { beforeSequence: first.sequence, limit: PAGE_SIZE })
      if (!isCurrent()) return
      messages.value = [...page.messages, ...messages.value]
      hasMore.value = page.hasMore
    } catch (error) {
      if (isCurrent()) loadError.value = formatUiError(error, 'companion.thread-failed')
    } finally {
      if (isCurrent()) loading.value = false
    }
  }

  function onEvent(event) {
    if (event?.event === 'thread') adoptThread(event.data.thread)
    else if (event?.event === 'title') adoptTitle(event.data)
    else if (draft.value) applyStreamEvent(draft.value, event)
  }

  function adoptThread(next) {
    thread.value = next
    hooks.onThread?.(next)
  }

  function adoptTitle({ threadId, title }) {
    if (thread.value?.id !== threadId) return
    adoptThread({ ...thread.value, title })
  }

  const withoutLocal = (list) => list.filter((message) => !message.local)

  function commit(result) {
    adoptThread(result.thread)
    const kept = withoutLocal(messages.value).filter((m) => m.id !== result.userMessage.id && m.id !== result.assistantMessage.id)
    messages.value = [...kept, result.userMessage, result.assistantMessage].sort((a, b) => a.sequence - b.sequence)
  }

  async function recover(error, request) {
    const known = request.threadId ?? thread.value?.id
    messages.value = withoutLocal(messages.value)
    if (known) {
      const detail = await getThread(known, { limit: PAGE_SIZE }).catch(() => null)
      // The last message could be another turn, or just the user while a tool is running.
      const saved = detail?.thread?.id === known && Array.isArray(detail.messages) && detail.messages.some(message =>
        message.role === 'assistant' && message.clientRequestId === request.clientRequestId &&
        ['completed', 'failed', 'cancelled'].includes(message.status))
      if (saved) {
        adoptThread(detail.thread)
        messages.value = detail.messages
        hasMore.value = detail.hasMore
        return
      }
    }
    const unconfirmed = error?.kind === 'outcome_unknown' || error?.code === 'tauri.empty'
    orphan.value = { request, error: failure(error), unconfirmed }
  }

  async function run(request) {
    // Replays share an idempotency key but never share a stream channel.
    const attempt = { clientRequestId: request.clientRequestId }
    activeAttempt = attempt
    sending.value = true
    orphan.value = null
    draft.value = emptyDraft()
    if (!request.retryUserMessageId) {
      messages.value = [...messages.value, localUserMessage(request)]
    }
    try {
      commit(await sendTurn(request, event => {
        if (activeAttempt === attempt) onEvent(event)
      }))
    } catch (error) {
      activeAttempt = null
      await recover(error, request)
    } finally {
      activeAttempt = null
      sending.value = false
      draft.value = null
    }
  }

  function send(content, references) {
    const text = String(content ?? '').trim()
    if (!text || sending.value || sendBlocked.value) return Promise.resolve()
    return run({
      threadId: thread.value?.id ?? null, clientRequestId: newClientRequestId(),
      content: text, references: references?.map(item => ({ ...item }))
    })
  }

  function retry(userMessage) {
    if (sending.value || sendBlocked.value || orphan.value) return Promise.resolve()
    const [user, answer] = messages.value.slice(-2)
    if (user?.role !== 'user' || user.id !== userMessage?.id || answer?.role !== 'assistant' ||
        !['failed', 'cancelled'].includes(answer.status) || answer.error?.retryable === false) return Promise.resolve()
    messages.value.pop()
    return run({
      threadId: thread.value.id, clientRequestId: newClientRequestId(),
      content: user.content, retryUserMessageId: user.id
    })
  }

  function retryOrphan() {
    const failed = orphan.value
    if (!failed || sending.value || sendBlocked.value) return Promise.resolve()
    if (!failed.unconfirmed && !failed.error.retryable) return Promise.resolve()
    return run(failed.request)
  }

  const stop = async () => {
    if (activeAttempt) await cancel(activeAttempt.clientRequestId).catch(() => false)
  }

  const patchMessage = (id, changes) => {
    messages.value = messages.value.map((message) => (message.id === id ? { ...message, ...changes } : message))
  }

  return {
    thread, messages, hasMore, loading, loadError, sending, draft, orphan, readOnly, sendBlocked, notConfigured,
    open, startNew, loadOlder, send, retry, retryOrphan, stop, patchMessage
  }
}

function localUserMessage({ content, references, clientRequestId }) {
  return {
    referenceLabels: references?.map(item => item.label),
    id: `local-${clientRequestId}`,
    threadId: '',
    role: 'user',
    content,
    status: 'completed',
    sequence: Number.MAX_SAFE_INTEGER,
    createdAt: new Date().toISOString(),
    local: true
  }
}
