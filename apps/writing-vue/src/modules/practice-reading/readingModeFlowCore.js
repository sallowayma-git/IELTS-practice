/**
 * Reading submission mapping, draft ownership and endless navigation.
 * No Vue / DOM / network — Node tests own these shapes.
 */

export function mapTauriSubmissionToUi(rawSub, options = {}) {
  if (!rawSub) return null
  const assetId = options.assetId || null
  const answers = options.answers || {}
  const markedQuestions = Array.isArray(options.markedQuestions) ? options.markedQuestions : []
  const durationSec = rawSub.attempt?.durationMs != null
    ? Math.floor(Math.max(0, Number(rawSub.attempt.durationMs) || 0) / 1000)
    : Math.round(Number(options.durationSec) || 0)
  const source = options.source || 'tauri'
  const correctCount = rawSub.score && rawSub.score.correct
  const questionCount = rawSub.score && rawSub.score.total
  const percentage = rawSub.score && rawSub.score.percentage
  return {
    sessionId: rawSub.attempt && rawSub.attempt.id,
    attemptId: rawSub.attempt && rawSub.attempt.id,
    assetId,
    activity: 'reading',
    status: 'submitted',
    score: rawSub.score && rawSub.score.accuracy,
    correctCount,
    questionCount,
    percentage,
    scoreInfo: {
      correct: Number(correctCount) || 0,
      totalQuestions: Number(questionCount) || 0,
      percentage: Number.isFinite(Number(percentage)) ? Number(percentage) : 0
    },
    duration: durationSec,
    answers,
    markedQuestions,
    answerComparison: Object.fromEntries(
      (rawSub.comparisons || []).map((entry) => [
        entry.questionId,
        {
          questionId: entry.questionId,
          userAnswer: entry.userAnswer,
          correctAnswer: entry.correctAnswer,
          isCorrect: entry.isCorrect,
          weight: entry.weight,
          matchMode: entry.matchMode
        }
      ])
    ),
    analysisSignals: rawSub.analysisSignals || null,
    singleAttemptAnalysis: rawSub.singleAttemptAnalysis || null,
    source
  }
}

export function buildEndlessNextRoute(nextAssetId, endlessSessionId) {
  const assetId = String(nextAssetId || '').trim()
  if (!assetId) return null
  const sessionId = String(endlessSessionId || '').trim()
  return {
    name: 'PracticeReading',
    params: { assetId },
    query: sessionId
      ? { mode: 'endless', endlessSessionId: sessionId }
      : { mode: 'endless' }
  }
}

/**
 * A resumable reading draft is owned by exactly one practice scope. Suite and
 * endless attempts both persist their owning session id in `suite_id`, so the
 * expected owner is whichever session the page was opened with; a standalone
 * single-passage draft has no owner.
 */
export function readingDraftOwnerMatches(attempt, options = {}) {
  const expectedOwnerId = String(options.suiteId || options.endlessSessionId || '').trim()
  const draftOwnerId = String(attempt?.suiteId || attempt?.suite_id || '').trim()
  return draftOwnerId === expectedOwnerId
}

export default {
  mapTauriSubmissionToUi,
  buildEndlessNextRoute,
  readingDraftOwnerMatches
}
