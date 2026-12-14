import { invokeCommand, unwrapCommandResponse } from './tauri-bridge.js'

/**
 * Both answer `{ today, dailyGoal, items }`: finished reading and listening
 * passages, ordered by due date, each with its `review` state.
 */
export async function loadReviewQueue() {
  return unwrapCommandResponse(await invokeCommand('review_queue'), 'review queue')
}

/** `grade` is 0 to 3; `null` takes today's rating back. */
export async function rateReview(assetId, grade) {
  return unwrapCommandResponse(await invokeCommand('review_rate', { assetId, grade }), 'review rating')
}
