/**
 * Where a Ref (citation, practice-thread source) leads.
 *
 * Attempt refs carry the activity and asset ID required by the review route.
 * Kinds without a page return null and render as plain chips.
 */
const STATIC_ROUTES = {
  writing: (ref) => ({ name: 'Result', params: { sessionId: ref.id } }),
  suite: (ref) => ({ name: 'PracticeReadingSuiteReview', params: { sessionId: ref.id } }),
  vocab: () => ({ name: 'Vocabulary' }),
  memory: () => ({ name: 'Notebook' }),
  journal: () => ({ name: 'Notebook' })
}

const ATTEMPT_ROUTES = {
  reading: (attempt) => ({ name: 'PracticeReadingReview', params: { assetId: attempt.assetId, sessionId: attempt.id } }),
  listening: (attempt) => ({ name: 'PracticeListeningReview', params: { assetId: attempt.assetId, attemptId: attempt.id } }),
  writing: (attempt) => ({ name: 'Result', params: { sessionId: attempt.id } })
}

export const isNavigableRef = (ref) => ref?.kind === 'thread' || ref?.kind === 'attempt' || ref?.kind in STATIC_ROUTES

/** @returns {Promise<object|null>} a vue-router location, or null when the ref has no page. */
export async function resolveRefRoute(ref) {
  if (ref?.kind === 'attempt') return ATTEMPT_ROUTES[ref.activity]?.(ref) ?? { name: 'History' }
  return STATIC_ROUTES[ref?.kind]?.(ref) ?? null
}
