/** Calendar page keys are already civil dates in the rendering device. */
export function deviceDay(value) {
  const at = value instanceof Date ? value : new Date(value)
  return new Date(at.getTime() - at.getTimezoneOffset() * 60000).toISOString().slice(0, 10)
}

// The desktop stores instants. A paired tablet receives the desktop's IANA
// zone once at startup. Older hosts and unknown zones use device-local time.
let lastZone
let formatter
function desktopClock() {
  const zone = typeof window !== 'undefined' && window.__LAN_MODE__ && window.__LAN_TIME_ZONE__
  if (!zone) return null
  if (zone === lastZone) return formatter
  lastZone = zone
  try {
    formatter = new Intl.DateTimeFormat('en-GB', {
      timeZone: zone, year: 'numeric', month: '2-digit', day: '2-digit',
      hour: '2-digit', minute: '2-digit', hourCycle: 'h23'
    })
  } catch {
    formatter = null
  }
  return formatter
}

/** The desktop's calendar day and minute of day at an instant. */
export function practiceTime(value) {
  if (value == null || value === '') return null
  const date = value instanceof Date ? value : new Date(value)
  if (!Number.isFinite(date.getTime())) return null
  if (typeof value === 'string' && /^\d{4}-\d\d-\d\d$/.test(value)) {
    return date.toISOString().slice(0, 10) === value ? { day: value, minute: 0 } : null
  }
  const clock = desktopClock()
  if (!clock) return { day: deviceDay(date), minute: date.getHours() * 60 + date.getMinutes() }
  const parts = Object.fromEntries(clock.formatToParts(date).map(({ type, value }) => [type, value]))
  return {
    day: `${parts.year}-${parts.month}-${parts.day}`,
    minute: Number(parts.hour) * 60 + Number(parts.minute)
  }
}

export const practiceDay = value => practiceTime(value)?.day || ''

export const practiceTimeZone = () => desktopClock()?.resolvedOptions().timeZone
