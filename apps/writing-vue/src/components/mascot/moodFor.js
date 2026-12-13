/** The mascot of a page state. The mood of a day comes from the host: modules/day-mood. */

const EMPTY_MOODS = { empty: 'calm', 'no-results': 'confused', error: 'hurt' }

/** Page or section state (`empty` | `no-results` | `error`) -> mascot mood. */
export function emptyMood(kind) {
  return EMPTY_MOODS[kind] || 'calm'
}
