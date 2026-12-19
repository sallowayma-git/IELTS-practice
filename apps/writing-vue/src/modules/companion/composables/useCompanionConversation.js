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
  // A turn the backend rejected before it persisted anything: shown as a failed note.
  const orphan = ref(null)
  let activeThreadId = null
  let activeRequestId = null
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
    activeThreadId = null
  }

  async function open(threadId) {
    if (sending.value) return
    const mine = ++opened
    reset()
    activeThreadId = threadId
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
    activeThreadId = next.id
    thread.value = next
    hooks.onThread?.(next)
  }

  function adoptTitle({ threadId, title }) {
    if (thread.value?.id !== threadId) return
    adoptThread({ ...thread.value, title })
  }

  const withoutLocal = (list) => list.filter((message) => !message.local)

  /** Drops the failed answer that follows the user message being retried. */
  function dropAnswerOf(userMessageId) {
    const index = messages.value.findIndex((message) => message.id === userMessageId)
    if (messages.value[index + 1]?.role === 'assistant') messages.value.splice(index + 1, 1)
  }

  function commit(result) {
    adoptThread(result.thread)
    const kept = withoutLocal(messages.value).filter((m) => m.id !== result.userMessage.id && m.id !== result.assistantMessage.id)
    messages.value = [...kept, result.userMessage, result.assistantMessage].sort((a, b) => a.sequence - b.sequence)
  }

  /** The backend persists failed turns; re-read them. Fall back to a local failed note. */
  async function recover(error, content, references) {
    const known = activeThreadId
    messages.value = withoutLocal(messages.value)
    if (known) {
      try {
        const detail = await getThread(known, { limit: PAGE_SIZE })
        thread.value = detail.thread
        messages.value = detail.messages
        hasMore.value = detail.hasMore
        const last = detail.messages.at(-1)
        if (last?.role === 'assistant' && last.status !== 'completed') return
        if (last?.role === 'user') return failOrphan(content, error, last.id)
      } catch { /* the failed note below still tells the truth */ }
    }
    failOrphan(content, error, null, references)
  }

  const failOrphan = (content, error, retryUserMessageId = null, references) => {
    orphan.value = { content, error: failure(error), retryUserMessageId, references }
  }

  async function run(content, { retryUserMessageId, references } = {}) {
    const clientRequestId = newClientRequestId()
    activeRequestId = clientRequestId
    sending.value = true
    orphan.value = null
    draft.value = emptyDraft()
    try {
      commit(await sendTurn({
        threadId: thread.value?.id ?? null,
        content,
        references,
        retryUserMessageId,
        clientRequestId
      }, event => {
        if (activeRequestId === clientRequestId) onEvent(event)
      }))
    } catch (error) {
      await recover(error, content, references)
    } finally {
      activeRequestId = null
      sending.value = false
      draft.value = null
    }
  }

  function send(content, references) {
    const text = String(content ?? '').trim()
    if (!text || sending.value || sendBlocked.value) return Promise.resolve()
    messages.value = [...messages.value, localUserMessage(text, references)]
    return run(text, { references })
  }

  function retry(userMessage) {
    if (sending.value || sendBlocked.value) return Promise.resolve()
    dropAnswerOf(userMessage.id)
    return run(userMessage.content, { retryUserMessageId: userMessage.id })
  }

  function retryOrphan() {
    const failed = orphan.value
    if (!failed || sending.value || sendBlocked.value) return Promise.resolve()
    if (failed.retryUserMessageId) return run(failed.content, { retryUserMessageId: failed.retryUserMessageId })
    messages.value = [...messages.value, localUserMessage(failed.content, failed.references)]
    return run(failed.content, { references: failed.references })
  }

  const stop = async () => {
    if (activeRequestId) await cancel(activeRequestId).catch(() => false)
  }

  const patchMessage = (id, changes) => {
    messages.value = messages.value.map((message) => (message.id === id ? { ...message, ...changes } : message))
  }

  return {
    thread, messages, hasMore, loading, loadError, sending, draft, orphan, readOnly, sendBlocked, notConfigured,
    open, startNew, loadOlder, send, retry, retryOrphan, stop, patchMessage
  }
}

function localUserMessage(content, references) {
  return {
    referenceLabels: references?.map(item => item.label),
    id: `local-${newClientRequestId()}`,
    threadId: '',
    role: 'user',
    content,
    status: 'completed',
    sequence: Number.MAX_SAFE_INTEGER,
    createdAt: new Date().toISOString(),
    local: true
  }
}
