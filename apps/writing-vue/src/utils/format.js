/**
 * Journal and memory display copy — product language only.
 *
 * Journal facts and memory values are structured records. Vue templates must
 * never interpolate those objects (Vue 3 stringifies them as JSON). Every
 * export here returns display strings.
 */

import { formatSkillKey } from '../modules/learner/labels.js'

function asObject(value) {
  if (!value) return null
  if (typeof value === 'object' && !Array.isArray(value)) return value
  if (typeof value !== 'string') return null
  const trimmed = value.trim()
  if (!trimmed.startsWith('{') && !trimmed.startsWith('[')) return null
  try {
    const parsed = JSON.parse(trimmed)
    return parsed && typeof parsed === 'object' && !Array.isArray(parsed) ? parsed : null
  } catch {
    return null
  }
}

function asArray(value) {
  if (Array.isArray(value)) return value
  return []
}

/**
 * The viewer's local calendar day ("YYYY-MM-DD") of an instant (a Date or an
 * RFC3339 string), or ''. This is the journal's notion of a day: the host
 * bounds a journal date by local midnights, so "today" must never be derived
 * from a UTC ISO string.
 */
export function localDay(instant) {
  const time = instant instanceof Date ? instant : new Date(String(instant || ''))
  if (Number.isNaN(time.getTime())) return ''
  const pad = (value) => String(value).padStart(2, '0')
  return `${time.getFullYear()}-${pad(time.getMonth() + 1)}-${pad(time.getDate())}`
}

export function formatJournalDate(value) {
  const raw = String(value || '').trim()
  const match = /^(\d{4})-(\d{2})-(\d{2})/.exec(raw)
  if (match) return `${Number(match[1])}年${Number(match[2])}月${Number(match[3])}日`
  const date = raw ? new Date(raw) : null
  if (!date || Number.isNaN(date.getTime())) return raw || '今天'
  return `${date.getFullYear()}年${date.getMonth() + 1}月${date.getDate()}日`
}

export function formatPreferenceValue(value) {
  if (value === null || value === undefined || value === '') return '已保存'
  if (typeof value === 'boolean') return value ? '开启' : '关闭'
  if (typeof value === 'number' && Number.isFinite(value)) return String(value)
  if (typeof value === 'string') {
    const trimmed = value.trim()
    const nested = asObject(trimmed)
    if (nested) return formatPreferenceValue(nested)
    if (trimmed.length > 80) return `${trimmed.slice(0, 77)}…`
    return trimmed
  }
  if (Array.isArray(value)) {
    if (!value.length) return '未设置'
    const parts = value.map(formatPreferenceValue).filter((part) => part && part !== '已保存')
    if (!parts.length) return '已保存'
    return parts.length > 3 ? `${parts.slice(0, 3).join('、')} 等` : parts.join('、')
  }
  if (typeof value === 'object') {
    if (typeof value.statement === 'string' && value.statement.trim()) return value.statement.trim()
    if (typeof value.label === 'string' && value.label.trim()) return value.label.trim()
    if ('enabled' in value) return formatPreferenceValue(Boolean(value.enabled))
    return '已保存的偏好'
  }
  return '已保存'
}

export function formatMemoryStatement(entry, readMemoryField) {
  const stmt = readMemoryField(entry, 'statement', '')
  if (stmt) return String(stmt)
  const key = readMemoryField(entry, 'preferenceKey', '') || readMemoryField(entry, 'preference_key', '')
  if (key) {
    const value = readMemoryField(entry, 'value', '')
    const display = formatPreferenceValue(value)
    const keyLabel = String(key).replace(/[_-]+/g, ' ')
    return display === '已保存' || display === '已保存的偏好'
      ? `偏好：${keyLabel}`
      : `${keyLabel} · ${display}`
  }
  return String(entry && entry.key || '记忆条目')
}

export const MEMORY_EVIDENCE_LIMITS = Object.freeze({ observations: 20, events: 50 })

export function memoryEvidenceIds(values) {
  return [...new Set(asArray(values).filter((id) => typeof id === 'string' && id.trim()).map((id) => id.trim()))]
}

function evidenceOriginal(value) {
  if (value === null || value === undefined || value === '') return ''
  const text = typeof value === 'string' ? value : JSON.stringify(value, null, 2)
  return text.length > 4000 ? `${text.slice(0, 4000)}\n…（原始记录过长，已截断）` : text
}

export function memoryEvidenceRoute(event) {
  if (!event.attemptId) return null
  if (event.activity === 'reading' && event.assetId) {
    return { name: 'PracticeReadingReview', params: { assetId: event.assetId, sessionId: event.attemptId } }
  }
  if (event.activity === 'writing' && /^attempt-[a-z0-9_-]{1,128}$/i.test(event.attemptId)) {
    return { name: 'Result', params: { sessionId: event.attemptId } }
  }
  return null
}

// Only explicit memory -> observation -> event references authorize evidence.
// Readers are injected so the same contract can be exercised without a host.
export async function resolveMemoryEvidence(observationIds, readers, userId = 'local') {
  const allIds = memoryEvidenceIds(observationIds)
  const ids = allIds.slice(0, MEMORY_EVIDENCE_LIMITS.observations)
  if (!ids.length) return { items: [], warnings: [], truncated: false }
  const batch = await readers.observations(ids)
  if (!Array.isArray(batch?.observations) || !Array.isArray(batch?.missingIds)) {
    throw new Error('观察证据响应无效，请重新读取。')
  }
  const byObservation = new Map(batch.observations.filter((row) => ids.includes(row.id) && row.userId === userId).map((row) => [row.id, row]))
  const observations = ids.map((id) => byObservation.get(id)).filter(Boolean)
  if (observations.some((row) => !Array.isArray(row.evidence) || row.evidence.some((ref) => !ref || typeof ref.eventId !== 'string' || !ref.eventId.trim()))) {
    throw new Error('观察证据引用无效，请重新读取。')
  }
  const eventIds = memoryEvidenceIds(observations.flatMap((row) => asArray(row.evidence).map((ref) => ref.eventId)))
  const selectedEventIds = eventIds.slice(0, MEMORY_EVIDENCE_LIMITS.events)
  const eventsBatch = selectedEventIds.length ? await readers.events(selectedEventIds) : { events: [], missingIds: [] }
  if (!Array.isArray(eventsBatch?.events) || !Array.isArray(eventsBatch?.missingIds)) {
    throw new Error('事件证据响应无效，请重新读取。')
  }
  const byEvent = new Map(eventsBatch.events.filter((row) => selectedEventIds.includes(row.id) && row.userId === userId).map((row) => [row.id, row]))
  const warnings = []
  const missingObservations = ids.filter((id) => !byObservation.has(id)).length
  const missingEvents = selectedEventIds.filter((id) => !byEvent.has(id)).length
  if (missingObservations) warnings.push(`${missingObservations} 条关联观察不可用，无法核验其证据。`)
  if (missingEvents) warnings.push(`${missingEvents} 条关联事件不可用，证据链不完整。`)
  if (batch.freshness && batch.freshness !== 'fresh') warnings.push('观察投影尚未更新，以下为现有记录。')
  const truncated = allIds.length > ids.length || eventIds.length > selectedEventIds.length
  if (truncated) warnings.push('本次最多读取 20 条观察、50 条关联事件；以下不是全部证据。')
  const items = observations.map((row) => ({
    id: row.id,
    source: `${row.id} · ${row.observationType} · ${row.observedAt} · ${row.scopeKey}`,
    original: evidenceOriginal(row.valueText) || evidenceOriginal(row.payload) || '该观察没有文字原文。',
    events: asArray(row.evidence).filter((ref) => byEvent.has(ref.eventId)).map((ref) => {
      const event = byEvent.get(ref.eventId)
      return {
        id: `${event.id}:${ref.evidenceRole}:${ref.ordinal}`,
        source: `${event.id} · ${ref.evidenceRole} · ${event.eventType} · ${event.occurredAt} · ${event.sourceKind}${event.sourceId ? ` / ${event.sourceId}` : ''}`,
        location: [event.assetId && `材料 ${event.assetId}`, event.attemptId && `练习 ${event.attemptId}`, event.questionId && `题目 ${event.questionId}`].filter(Boolean).join(' · '),
        original: evidenceOriginal(event.payload) || '该事件没有文字原文。',
        route: memoryEvidenceRoute(event)
      }
    })
  }))
  return { items, warnings, truncated }
}

export { formatSkillKey }
