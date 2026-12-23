import { ensureSession } from '../../api/jiufen.js'
import { t } from '../../i18n/index.js'

export function isSuiteSubmissionCommitted(suite, assetId) {
  return suite?.status === 'completed'
    || Boolean(suite?.sequence?.some(entry => entry.assetId === assetId && entry.status === 'submitted'))
}

export function canOpenSuitePart(suite, index) {
  const entry = suite?.sequence?.[index]
  if (!entry || entry.missingSnapshot) return false
  const { flowMode, workflow, currentIndex, status } = suite
  if (entry.status === 'submitted') return flowMode !== 'simulation' || status === 'completed'
  return status === 'active' && (flowMode === 'classic' || (flowMode === 'simulation' && Boolean(workflow)) || index === currentIndex)
}

/**
 * Answers the source already holds but the suite has not booked are frozen until
 * a retry books them or the set ends. A simulation freezes as a whole.
 */
export function isSuitePartSent(suite, assetId) {
  const sent = suite?.status === 'active' ? suite.sentAssetIds || [] : []
  return suite?.flowMode === 'simulation' ? sent.length > 0 : sent.includes(assetId)
}

/**
 * The suite clock as last checkpointed. Progress saved from a sent part carries
 * this, so looking at it adds no time to any part and leaves the clock stopped.
 */
function heldTimer({ timer, workflow }) {
  return { ...timer, running: false, pausedAtMs: timer.anchorMs + (timer.pausedOffsetMs || 0) + (workflow?.elapsedMs || 0) }
}

// A review and the suite overview have no running practice clock of their own.
export function suiteProgress(suite, assetId, nextIndex, position, readTimer) {
  const timerSnapshot = isSuitePartSent(suite, assetId) ? heldTimer(suite)
    : !readTimer || isSuiteSubmissionCommitted(suite, assetId) ? suite.timer : readTimer()
  return { suiteId: suite.sessionId, assetId, nextIndex, position, timerSnapshot }
}

/**
 * End a set. A plain cancel first; only if a result cannot be fetched is the
 * learner asked whether to give it up. Resolves to null when they decline.
 */
export async function endSuite(suite, { cancel, confirm, ask = true }) {
  const mayBeSent = suite.sentAssetIds?.length ? [t('reading.suite-end-may-send')] : []
  if (ask && !confirm([t('reading.ending-this-set-stops-further-answers'), ...mayBeSent].join('\n'))) return null
  // Only a set with answers at the source has a result to fetch there.
  const signedOut = mayBeSent.length > 0 && !await ensureSession().catch(() => false)
  const observed = { expectedUpdatedAt: suite.updatedAt, expectedSentAssetIds: suite.sentAssetIds || [] }
  try {
    return await cancel(suite.sessionId, false, observed)
  } catch (failure) {
    if (failure?.code !== 'modes.suite_unsettled') throw failure
    const question = [failure.message, ...(signedOut ? [t('reading.suite-end-sign-in')] : []),
      t('reading.suite-force-end-confirm'), ...mayBeSent]
    return confirm(question.join('\n')) ? cancel(suite.sessionId, true, observed) : null
  }
}

/** Edits made after an answer was sent live on as a single-paper draft: say so. */
export function announceRecoveredDraft(result, notify = message => window.alert(message)) {
  if (result?.submitted?.some(part => part.recoveredDraftId)) {
    notify(t('reading.suite-recovered-draft'))
  }
}
