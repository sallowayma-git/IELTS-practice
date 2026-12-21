export const READING_ACTIVITY = 'reading'
export const READING_COACH_ENABLED_SETTING_KEY = 'practice.readingCoach.enabled'

export function normalizeReadingRecordId(value: unknown): string {
  return String(value || '').trim()
}

export function normalizeReadingCoachEnabled(value: unknown, fallback = true): boolean {
  if (value === undefined || value === null || value === '') {
    return Boolean(fallback)
  }
  if (typeof value === 'boolean') {
    return value
  }
  if (typeof value === 'number') {
    return value !== 0
  }
  const normalized = String(value).trim().toLowerCase()
  if (['false', '0', 'off', 'disabled', 'no'].includes(normalized)) {
    return false
  }
  if (['true', '1', 'on', 'enabled', 'yes'].includes(normalized)) {
    return true
  }
  return Boolean(fallback)
}
