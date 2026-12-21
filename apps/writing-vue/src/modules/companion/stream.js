/**
 * Streaming draft for one assistant turn.
 *
 * `segments` keeps the backend's event order: text and tool steps interleave
 * exactly as they arrived (an explanation may precede the first tool call).
 *   segment = { type: 'text', text } | { type: 'tool', callId, tool, label, state, summary? }
 *   tool.state = 'running' | 'done' | 'failed'
 */

export const emptyDraft = () => ({ segments: [], memoryCard: null, scheduleEdits: [], goalEdit: null })

function appendText(draft, text) {
  const last = draft.segments.at(-1)
  if (last?.type === 'text') last.text += text
  else draft.segments.push({ type: 'text', text })
}

function finishTool(draft, { callId, ok, summary }) {
  const step = draft.segments.find((segment) => segment.type === 'tool' && segment.callId === callId)
  if (!step) return
  step.state = ok ? 'done' : 'failed'
  if (summary) step.summary = summary
}

const reducers = {
  delta: (draft, data) => appendText(draft, String(data?.text ?? '')),
  toolStart: (draft, data) => draft.segments.push({ type: 'tool', callId: data.callId, tool: data.tool, label: data.label, state: 'running' }),
  toolEnd: finishTool,
  memoryProposal: (draft, data) => { draft.memoryCard = data.card },
  scheduleEdits: (draft, data) => { draft.scheduleEdits = data.edits },
  goalEdit: (draft, data) => { draft.goalEdit = data.edit }
}

/** Applies a stream event to the draft. Events the draft does not own are ignored. */
export function applyStreamEvent(draft, event) {
  reducers[event?.event]?.(draft, event.data)
  return draft
}

export const draftText = (draft) => draft.segments.filter((s) => s.type === 'text').map((s) => s.text).join('')
