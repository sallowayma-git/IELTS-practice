/**
 * Companion (global AI coach "Nina") client.
 *
 * The contract below follows the backend design; the ts-rs generated types are
 * the source of truth. Once they land in types/generated/, replace these
 * typedefs with imports.
 *
 * @typedef {'reading'|'listening'|'writing'|'vocabulary'} Activity
 * @typedef {{ kind: 'attempt', id: string, label?: string, activity: Activity, assetId: string } |
 *   { kind: 'writing'|'vocab'|'thread'|'memory'|'journal'|'suite', id: string, label?: string, activity?: Activity, assetId?: string }} Ref
 * @typedef {{ activity: 'reading'|'listening'|'writing'|'vocabulary', label: string, ref?: Ref }} ThreadSource
 * @typedef {{
 *   id: string, title: string, kind: 'companion'|'practice', pinned: boolean,
 *   preview: string, matchSnippet?: string, messageCount: number,
 *   lastMessageAt: string, createdAt: string, source?: ThreadSource
 * }} ThreadSummary
 * @typedef {{ callId: string, tool: string, label: string, summary?: string, ok: boolean }} ToolStep
 * @typedef {{ id: string, text: string, state: 'pending'|'confirmed'|'dismissed' }} MemoryCard
 * @typedef {{
 *   id: string, threadId: string, clientRequestId?: string, role: 'user'|'assistant', content: string,
 *   status: 'completed'|'failed'|'cancelled', sequence: number, createdAt: string,
 *   toolTrail?: ToolStep[], citations?: Ref[], memoryCard?: MemoryCard,
 *   goalEdit?: import('@/types/generated/GoalEdit').GoalEdit,
 *   feedback?: 'thumbs_up'|'thumbs_down',
 *   error?: { code: string, message: string, retryable: boolean }
 * }} ConversationMessage
 * @typedef {{
 *   name: string, aiConfigured: boolean,
 *   greeting: import('@/types/generated/CompanionGreeting').CompanionGreeting,
 *   suggestions: import('@/types/generated/CompanionSuggestion').CompanionSuggestion[]
 * }} CompanionProfile
 * @typedef {{ items: ThreadSummary[], nextCursor?: string }} ThreadPage
 * @typedef {{ thread: ThreadSummary, messages: ConversationMessage[], hasMore: boolean }} ThreadDetail
 * @typedef {{ thread: ThreadSummary, userMessage: ConversationMessage, assistantMessage: ConversationMessage }} SendResult
 *
 * Channel events (`{ event, data }`):
 *   thread          { thread }
 *   toolStart       { callId, tool, label }
 *   toolEnd         { callId, ok, summary? }
 *   delta           { text }
 *   memoryProposal  { card }
 *   title           { threadId, title }
 *   scheduleEdits   { edits }
 *   goalEdit        { edit }
 *
 * @typedef {{ event: string, data: any }} CompanionEvent
 */

import { Channel } from '@tauri-apps/api/core'
import { invokeData as call } from '@/api/tauri-bridge.js'

/** @returns {Promise<CompanionProfile>} */
export const getProfile = () => call('companion_profile_get')

/** @returns {Promise<CompanionProfile>} */
export const setProfileName = (name) => call('companion_profile_set_name', { name })

/**
 * @param {{ query?: string, filter?: 'all'|'companion'|'practice', cursor?: string, limit?: number }} request
 * @returns {Promise<ThreadPage>}
 */
export const listThreads = (request = {}) => call('companion_threads_list', { request })

/** @returns {Promise<ThreadDetail>} */
export const getThread = (threadId, { beforeSequence, limit } = {}) =>
  call('companion_thread_get', { threadId, beforeSequence, limit })

/**
 * Sends one turn. `onEvent` receives the streamed events in arrival order; the
 * resolved value is the authoritative final result.
 * @param {{ threadId?: string|null, content: string, references?: { kind: string, label: string, id?: string, text?: string }[], retryUserMessageId?: string, clientRequestId: string }} request
 * @param {(event: CompanionEvent) => void} onEvent
 * @returns {Promise<SendResult>}
 */
export function send(request, onEvent) {
  const channel = new Channel()
  channel.onmessage = (event) => onEvent?.(event)
  return call('companion_send', { request, onEvent: channel })
}

/** @returns {Promise<boolean>} */
export const cancel = (clientRequestId) => call('companion_cancel', { clientRequestId })

/**
 * Takes back what an answer changed on the schedule. Done once: asking again
 * returns the same outcome.
 * @returns {Promise<import('@/types/generated/ScheduleEdit').ScheduleEdit[]>}
 */
export const undoSchedule = (messageId) => call('companion_schedule_undo', { messageId })

/**
 * Puts back the exam goal an answer changed. Done once: asking again returns
 * the same outcome; refused when the learner changed the goal since.
 * @returns {Promise<import('@/types/generated/GoalEdit').GoalEdit>}
 */
export const undoGoal = (messageId) => call('companion_goal_undo', { messageId })

/** @returns {Promise<ThreadSummary>} */
export const renameThread = (threadId, title) => call('companion_thread_rename', { threadId, title })

/** @returns {Promise<ThreadSummary>} */
export const pinThread = (threadId, pinned) => call('companion_thread_pin', { threadId, pinned })

/** @returns {Promise<boolean>} */
export const deleteThread = (threadId) => call('companion_thread_delete', { threadId })

export const newClientRequestId = () => crypto.randomUUID()
