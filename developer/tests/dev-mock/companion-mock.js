/**
 * Dev-mock commands for the companion (Nina) page. In-memory, reset on reload.
 * Follows the companion contract in apps/writing-vue/src/api/companion-client.js.
 * `?mockCompanion=unconfigured` reports AI as not configured.
 */
const DAY = 86_400_000
const iso = (offsetMs) => new Date(Date.now() - offsetMs).toISOString()
const fail = (code, message) => Object.assign(new Error(message), { envelope: { code, message, retryable: false } })
const plainText = (text) => text.replace(/[*`#>]/g, '').replace(/\s+/g, ' ').trim()
const readingRef = { kind: 'attempt', id: 'a1', activity: 'reading', assetId: 'C17-T2-P1', label: '阅读 · C17 T2 P1' }

const ANSWER = [
  ['delta', { text: '先说结论：你最近的判断题主要丢分在 **Not Given** 和 *False* 的区分上。\n\n' }],
  ['toolStart', { callId: 'c1', tool: 'reading_attempts', label: '翻看最近的阅读练习' }],
  ['toolEnd', { callId: 'c1', ok: true, summary: '翻看了最近的阅读练习 · 找到 3 道判断题错题' }],
  ['toolStart', { callId: 'c2', tool: 'mistakes', label: '查看错题本' }],
  ['toolEnd', { callId: 'c2', ok: true, summary: '查看了错题本 · 2 条同类记录' }],
  ['delta', { text: '### 先看原文\n\n> The council has not published any figures on bicycle use.\n\n这句话只说"没有公布数据"，所以不能判 False：\n\n1. 先找题干关键词\n2. 再判断原文是否**明确**否定\n3. 没有信息就选 Not Given\n\n' }],
  ['memoryProposal', { card: { id: 'm1', text: '判断题里 False 与 Not Given 容易混，需要对照原文逐句确认', state: 'pending' } }],
]

// Asking her to plan something changes the mock schedule: one add, one retime.
const PLAN = [
  ['toolStart', { callId: 'p0', tool: 'get_study_plan', label: '查看日程' }],
  ['toolEnd', { callId: 'p0', ok: true, summary: '查看了日程' }],
  ['toolStart', { callId: 'p1', tool: 'edit_schedule', label: '改日程' }],
  ['scheduleEdits', {}],
  ['toolEnd', { callId: 'p1', ok: true, summary: '改了日程' }],
  ['delta', { text: '明天上午 10:00 安排了一篇判断题为主的阅读，今天的写作练习往后挪了两个小时，已经改好了。' }],
]

export function createCompanionHandlers(host, { feedbackFor, cardStateFor, planEdits, undoEdits } = {}) {
  const scenario = new URLSearchParams(globalThis.window?.location?.search).get('mockCompanion')
  let profile = {
    name: 'Nina',
    greeting: { period: 'morning', topic: 'stuck' },
    suggestions: [{ id: 'mistakes' }, { id: 'task2' }, { id: 'week' }],
    aiConfigured: scenario !== 'unconfigured'
  }
  const summary = (id, title, extra = {}) => ({
    id, title, kind: 'companion', pinned: false, preview: '上次聊到判断题……', messageCount: 2,
    lastMessageAt: iso(DAY / 4), createdAt: iso(DAY), ...extra
  })
  const threads = [
    summary('t1', '判断题总是错', { pinned: true, preview: '先说结论：你最近的判断题主要丢分在 Not Given' }),
    summary('t2', '写作 Task 2 结构', { lastMessageAt: iso(DAY * 1.2), preview: '开头段可以更直接地表明立场' }),
    summary('t3', '听力 Section 3 填空', { lastMessageAt: iso(DAY * 4), preview: '拼写错误集中在复数形式' }),
    summary('t4', '为什么选 B', {
      kind: 'practice', lastMessageAt: iso(DAY * 9), preview: '这一题的定位句在第三段', messageCount: 2,
      source: { activity: 'reading', label: '阅读 · Cambridge 17 Test 2 Passage 1', ref: readingRef }
    })
  ]
  const messages = { t1: [
    { id: 'm1', threadId: 't1', role: 'user', content: '我的判断题总是错，怎么办？', status: 'completed', sequence: 1, createdAt: iso(DAY / 4) },
    { id: 'm2', threadId: 't1', role: 'assistant', content: '### 先看原文\n\n> The council has not published any figures.\n\n只说"没有公布"，不能判 **False**。', status: 'completed', sequence: 2, createdAt: iso(DAY / 4),
      toolTrail: [{ callId: 'x', tool: 'reading_attempts', label: '翻看了最近的阅读练习', summary: '翻看了最近的阅读练习 · 找到 3 道判断题错题', ok: true }, { callId: 'y', tool: 'mistakes', label: '查看了错题本', ok: true }],
      citations: [readingRef, { kind: 'vocab', id: 'v1', label: '生词 · figures' }] }
  ] }
  const active = new Map()

  const find = (id) => threads.find((thread) => thread.id === id) || (() => { throw fail('companion.not_found', '对话不存在') })()
  const assistant = (threadId, sequence, content, status) => ({ id: `${threadId}-a-${sequence}`, threadId, role: 'assistant', content, status, sequence, createdAt: new Date().toISOString() })

  async function stream(emit, turn, replyId, steps) {
    const result = { text: '', toolTrail: [] }
    for (const [event, data] of steps) {
      await new Promise((resolve) => setTimeout(resolve, 650))
      if (turn.cancelled) break
      if (event === 'delta') result.text += data.text
      if (event === 'toolEnd') {
        const [, start] = steps.find(([kind, item]) => kind === 'toolStart' && item.callId === data.callId)
        result.toolTrail.push({ ...data, tool: start.tool, label: data.summary.split(' · ')[0] })
      }
      if (event === 'scheduleEdits') {
        result.scheduleEdits = planEdits()
        emit(event, { edits: result.scheduleEdits })
        continue
      }
      if (event === 'memoryProposal') {
        result.card = { ...data.card, id: `${replyId}:0` }
        emit(event, { card: result.card })
        continue
      }
      emit(event, data)
    }
    return result
  }

  return {
    companion_profile_get: () => ({ ...profile }),
    companion_profile_set_name: ({ name }) => { profile = { ...profile, name: String(name).trim() }; return { ...profile } },
    companion_threads_list: ({ request = {} }) => {
      const query = String(request.query || '').trim().toLowerCase()
      const items = threads
        .filter((t) => (request.filter && request.filter !== 'all' ? t.kind === request.filter : true))
        .filter((t) => !query || `${t.title} ${t.preview}`.toLowerCase().includes(query))
        .map((t) => (query ? { ...t, matchSnippet: t.preview } : t))
      return { items, nextCursor: null }
    },
    companion_thread_get: ({ threadId, beforeSequence = Infinity, limit = 40 }) => {
      const eligible = (messages[threadId] || []).filter((message) => message.sequence < beforeSequence)
      return {
        thread: find(threadId),
        messages: eligible.slice(-limit).map((message) => ({
          ...message,
          feedback: feedbackFor?.(message.id),
          memoryCard: message.memoryCard && { ...message.memoryCard, state: cardStateFor?.(message.id) || message.memoryCard.state }
        })),
        hasMore: eligible.length > limit
      }
    },
    companion_thread_rename: ({ threadId, title }) => Object.assign(find(threadId), { title }),
    companion_thread_pin: ({ threadId, pinned }) => Object.assign(find(threadId), { pinned }),
    companion_thread_delete: ({ threadId }) => { threads.splice(threads.indexOf(find(threadId)), 1); return true },
    companion_schedule_undo: ({ messageId }) => {
      const message = Object.values(messages).flat().find((row) => row.id === messageId)
      if (!message?.scheduleEdits) throw fail('companion.invalid_request', '这条回复没有日程改动')
      if (message.scheduleEdits.every((edit) => !edit.undo)) {
        undoEdits(message.scheduleEdits).forEach((outcome, index) => { message.scheduleEdits[index].undo = outcome })
      }
      return JSON.parse(JSON.stringify(message.scheduleEdits))
    },
    companion_goal_undo: ({ messageId }) => {
      const message = Object.values(messages).flat().find((row) => row.id === messageId)
      if (!message?.goalEdit) throw fail('companion.invalid_request', '这条回复没有目标改动')
      message.goalEdit.undo = 'undone'
      return JSON.parse(JSON.stringify(message.goalEdit))
    },
    companion_cancel: ({ clientRequestId }) => {
      const turn = active.get(clientRequestId)
      if (!turn) return false
      turn.cancelled = true
      return true
    },
    companion_send: async ({ request, onEvent }) => {
      const turn = { cancelled: false }
      active.set(request.clientRequestId, turn)
      try {
        return await sendTurn(request, onEvent, turn)
      } finally {
        active.delete(request.clientRequestId)
      }
    }
  }

  async function sendTurn(request, onEvent, turn) {
    const isNew = !request.threadId
    const thread = isNew ? summary(`t-${request.clientRequestId}`, plainText(request.content).slice(0, 16), { messageCount: 0, preview: '' }) : find(request.threadId)
    if (isNew) threads.unshift(thread)
    const list = (messages[thread.id] ||= [])
    const sequence = list.length + 1
    const userMessage = request.retryUserMessageId
      ? list.find((message) => message.id === request.retryUserMessageId && message.role === 'user')
      : { id: `${thread.id}-u-${sequence}`, threadId: thread.id, role: 'user', content: request.content, status: 'completed', sequence, createdAt: new Date().toISOString() }
    if (!userMessage) throw fail('companion.not_found', '原消息不存在')
    if (!request.retryUserMessageId) list.push(userMessage)
    let index = 0
    const emit = (event, data) => host.send(onEvent, index++, { event, data })
    await Promise.resolve()
    emit('thread', { thread })
    const reply = assistant(thread.id, userMessage.sequence + 1, '', 'completed')
    reply.clientRequestId = request.clientRequestId
    let error
    if (turn.cancelled) {
      reply.status = 'cancelled'
    } else if (!profile.aiConfigured || scenario === 'failed') {
      error = profile.aiConfigured
        ? fail('companion.provider_failed', 'AI 回复失败')
        : fail('companion.ai_not_configured', '还没有配置 AI')
      reply.status = 'failed'
      reply.error = error.envelope
    } else {
      const planning = /安排|清单/.test(request.content)
      const { text, toolTrail, card, scheduleEdits } = await stream(emit, turn, reply.id, planning ? PLAN : ANSWER)
      Object.assign(reply, { content: text, toolTrail, scheduleEdits, status: turn.cancelled ? 'cancelled' : 'completed' })
      if (!turn.cancelled && !planning) Object.assign(reply, { citations: [readingRef], memoryCard: card })
    }
    list.splice(userMessage.sequence, Number(!!request.retryUserMessageId), reply)
    Object.assign(thread, { messageCount: list.length, lastMessageAt: reply.createdAt, preview: plainText(reply.content || userMessage.content).slice(0, 40) })
    if (error) {
      emit('thread', { thread })
      throw error
    }
    return { thread: { ...thread }, userMessage, assistantMessage: reply }
  }
}
