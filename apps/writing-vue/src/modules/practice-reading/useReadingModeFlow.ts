import { t } from '../../i18n/index.js'
import { nextTick, unref, type MaybeRefOrGetter, type Ref } from 'vue'
import type { Router } from 'vue-router'
import { isTauriRuntime } from '@/api/tauri-bridge.js'
import type { usePracticeSuite } from '../practice-library/usePracticeSuite.js'
import {
  cancelEndless as tauriCancelEndless,
  createMemorize as tauriCreateMemorize,
  finishMemorize as tauriFinishMemorize,
  getEndless as tauriGetEndless,
  submitEndless as tauriSubmitEndless
} from '@/api/modes-repository.js'
import {
  buildEndlessNextRoute,
  mapTauriSubmissionToUi
} from './readingModeFlowCore.js'

const ENDLESS_COUNTDOWN_SEC = 5

function resolveSource<T>(source: MaybeRefOrGetter<T> | undefined): T | undefined {
  if (typeof source === 'function') {
    return (source as () => T)()
  }
  return unref(source)
}

export interface ReadingModeFlowOptions {
  router: Router
  routeQuerySource?: MaybeRefOrGetter<Record<string, unknown> | undefined>
  reviewRouteQuery?: () => Record<string, string>
  practiceSuite: ReturnType<typeof usePracticeSuite>
  suiteSubmitFailed?: Ref<boolean | 'whole'>
  unansweredInSet?: (whole: boolean) => number
  assetSource: MaybeRefOrGetter<any>
  submission: Ref<any>
  suiteSession: Ref<any>
  submitting: Ref<boolean>
  leaving: Ref<boolean>
  submitError: Ref<string>
  snapshotMessage: Ref<string>
  endlessCountdown: Ref<number>
  endlessNextAssetId: Ref<string>
  activeMemorizeAttemptId: Ref<string>
  activeSuiteSessionId: MaybeRefOrGetter<string>
  activeEndlessSessionId: MaybeRefOrGetter<string>
  isEndlessMode: MaybeRefOrGetter<boolean>
  isMemorizeMode: MaybeRefOrGetter<boolean>
  reviewMode: MaybeRefOrGetter<boolean>
  canSubmit: MaybeRefOrGetter<boolean>
  canRecycleSubmittedAttempt: MaybeRefOrGetter<boolean>
  returnRoute: MaybeRefOrGetter<any>
  getAttemptId: () => string
  setAttemptId: (id: string) => void
  newAttemptId: () => string
  submitSingleAttempt: (input: Record<string, unknown>) => Promise<{ submission: any }>
  snapshotAnswerMap: () => Record<string, unknown>
  markedQuestions: MaybeRefOrGetter<string[]>
  flushHighlightWrites?: () => Promise<boolean>
  highlightSnapshot: MaybeRefOrGetter<unknown[]>
  buildRevisions?: () => Record<string, { answer: string; elapsedMs: number }>
  buildPersistedQuestionTimeline: () => any[]
  getPracticeTimerSnapshot: () => unknown
  resolvePracticeTiming: (factor: number, timerSnapshot: unknown) => {
    startTimeMs: number
    endTimeMs: number
    effectiveEndTimeMs: number
    duration: number
  }
  flushActiveQuestionVisit: () => void
  stopPracticeTimer: () => void
  flushDraft?: () => Promise<boolean>
  startPracticeTimer: () => void
  setPracticeTimerElapsedSeconds: (seconds: number) => void
  assignAnswer: (questionId: string, value: unknown) => void
  syncDomAnswers: () => void
  setReadOnlyDomControls: (readonly: boolean) => void
  restoreHighlightsFromRecords: (records?: unknown[]) => void
  setReadingCoachOpen: (open: boolean) => void
  resetAnswers?: () => void
  restoreSubmittedMetadata?: (submission: any) => void
  loadSourceSubmission?: (attemptId: string) => Promise<any>
  loadSourceReview?: () => unknown
  recycleSubmittedAttempt?: () => void | Promise<void>
}

export function useReadingModeFlow(options: ReadingModeFlowOptions) {
  let endlessTimer: number | null = null
  let memorizeFinishRequested = false

  function asset() {
    return resolveSource(options.assetSource)
  }

  function activeSuiteSessionId() {
    return String(resolveSource(options.activeSuiteSessionId) || '').trim()
  }

  function activeEndlessSessionId() {
    return String(resolveSource(options.activeEndlessSessionId) || '').trim()
  }

  function isEndlessMode() {
    return Boolean(resolveSource(options.isEndlessMode))
  }

  function isMemorizeMode() {
    return Boolean(resolveSource(options.isMemorizeMode))
  }

  function reviewMode() {
    return Boolean(resolveSource(options.reviewMode))
  }

  function canSubmit() {
    return resolveSource(options.suiteSession)?.status !== 'completed' && Boolean(resolveSource(options.canSubmit))
  }

  function clearEndlessTimer() {
    if (endlessTimer != null) {
      window.clearInterval(endlessTimer)
      endlessTimer = null
    }
    options.endlessCountdown.value = 0
  }

  function goToNextEndlessAsset() {
    if (options.leaving.value) return
    const route = buildEndlessNextRoute(options.endlessNextAssetId.value, activeEndlessSessionId())
    if (!route) return
    clearEndlessTimer()
    options.router.push(route)
  }

  async function handleLeave() {
    if (options.leaving.value) return false
    options.leaving.value = true
    try {
      if (isEndlessMode()) {
        if (options.flushDraft && !await options.flushDraft()) return false
        // Stop the local timer first: it must not route to the next asset while
        // Rust is still deciding whether the authoritative session was cancelled.
        clearEndlessTimer()
        const sessionId = activeEndlessSessionId()
        if (sessionId && isTauriRuntime()) {
          try {
            await tauriCancelEndless(sessionId)
          } catch (error) {
            console.warn('cancel endless session failed', error)
            options.submitError.value = t('reading.could-not-exit-endless-mode-the')
            return false
          }
        }
        options.endlessNextAssetId.value = ''
      }

      if (isMemorizeMode()) {
        const finished = await finishActiveMemorizeSession()
        if (!finished) {
          options.submitError.value = t('reading.could-not-exit-memorisation-your-current')
          return false
        }
      }

      await options.router.push(resolveSource(options.returnRoute))
      return true
    } catch (error) {
      console.error('leave reading mode failed', error)
      options.submitError.value = t('reading.could-not-exit-reading-practice-try')
      return false
    } finally {
      options.leaving.value = false
    }
  }

  async function stopEndlessMode() {
    return handleLeave()
  }

  async function reconcileEndlessRoute(isCurrent: () => boolean = () => true) {
    if (!isEndlessMode() || activeSuiteSessionId() || !isTauriRuntime()) {
      return true
    }
    const sessionId = activeEndlessSessionId()
    const currentAssetId = String(asset()?.id || '').trim()
    if (!sessionId || !currentAssetId) {
      options.submitError.value = t('reading.the-endless-session-or-passage-is')
      return false
    }
    const { session } = await tauriGetEndless(sessionId)
    if (!isCurrent() || !isEndlessMode() || asset()?.id !== currentAssetId) return false
    const authoritativeAssetId = String(session?.currentAssetId || '').trim()
    if (!authoritativeAssetId) {
      await stopEndlessMode()
      return false
    }
    if (authoritativeAssetId === currentAssetId) {
      return true
    }
    const route = buildEndlessNextRoute(authoritativeAssetId, sessionId)
    if (!route) {
      options.submitError.value = t('reading.the-next-passage-in-endless-mode')
      return false
    }
    await options.router.replace(route)
    return false
  }

  async function scheduleEndlessNext(preferredNextId: string | null = null) {
    if (!isEndlessMode() || activeSuiteSessionId()) {
      return
    }
    try {
      let nextId = String(preferredNextId || '').trim()
      if (!nextId && activeEndlessSessionId() && isTauriRuntime()) {
        try {
          const { session } = await tauriGetEndless(activeEndlessSessionId())
          nextId = String(session?.currentAssetId || '').trim()
        } catch (err) {
          console.warn('load endless session failed', err)
        }
      }
      if (!nextId) {
        const stopped = await stopEndlessMode()
        if (stopped) {
          options.submitError.value = t('reading.endless-mode-finished-because-no-more')
        }
        return
      }
      options.endlessNextAssetId.value = nextId
      clearEndlessTimer()
      options.endlessCountdown.value = ENDLESS_COUNTDOWN_SEC
      endlessTimer = window.setInterval(() => {
        options.endlessCountdown.value -= 1
        if (options.endlessCountdown.value <= 0) {
          goToNextEndlessAsset()
        }
      }, 1000)
    } catch (error: any) {
      console.error('无尽模式续题失败:', error)
      options.submitError.value = error?.message
        ? t('reading.could-not-continue-endless-mode-2', { p0: (error.message) })
        : t('reading.could-not-continue-endless-mode-return')
    }
  }

  async function openCompletedSuiteReview() {
    const sessionId = activeSuiteSessionId()
    if (!sessionId || options.leaving.value || resolveSource(options.suiteSession)?.status !== 'completed') return
    options.leaving.value = true
    options.submitError.value = ''
    try {
      const failure = await options.router.replace(options.practiceSuite.completedRoute())
      if (failure) throw failure
    } catch (failure) {
      console.warn('打开已提交套题复盘失败:', failure)
      options.submitError.value = t('reading.full-set-answers-were-saved-review')
    } finally {
      options.leaving.value = false
    }
  }

  async function submitWorkflow(whole: boolean) {
    const suite = options.practiceSuite
    const failed = await suite.grade(suite.simulation.value ? undefined : options.buildRevisions?.(), whole)
    if (failed) {
      throw new Error(t('reading.suite-part-submit-failed', { p0: failed.category, p1: failed.message }))
    }
    if (options.suiteSession.value.status === 'completed') {
      await openCompletedSuiteReview()
      return
    }
    if (!suite.partSubmitted.value) throw new Error(t('reading.full-set-submission-has-not-finished'))
    if (options.suiteSession.value.flowMode !== 'stationary') {
      options.submitting.value = false
      const failure = await options.router.replace(suite.afterSubmit())
      if (failure) throw failure
      return
    }
    // Stationary reading keeps its inline review, including after a lost reply.
    const saved = await options.loadSourceSubmission!(suite.entry.value.attemptId)
    await showSubmission(saved, saved.duration || 0)
    void options.loadSourceReview?.()
  }

  async function openSubmittedReview() {
    const completed = options.submission.value
    const assetId = String(completed?.assetId || asset()?.id || '').trim()
    const sessionId = String(completed?.attemptId || completed?.sessionId || '').trim()
    if (!completed || options.leaving.value || activeSuiteSessionId() || isEndlessMode()) return

    options.leaving.value = true
    options.submitError.value = ''
    try {
      if (!assetId || !sessionId) throw new Error(t('reading.the-review-record-id-is-missing'))
      const failure = await options.router.replace({
        name: 'PracticeReadingReview',
        params: { assetId, sessionId },
        query: {
          ...options.reviewRouteQuery?.(),
          ...(completed.recoveredDraftId ? { recovered: '1' } : {})
        }
      })
      if (failure) throw failure
    } catch (failure) {
      console.warn('打开已提交阅读复盘失败:', failure)
      options.submitError.value = t('reading.your-answers-were-saved-review-is')
    } finally {
      options.leaving.value = false
    }
  }

  async function showSubmission(submission: any, durationSec: number) {
    options.submission.value = submission || null
    if (submission) options.restoreSubmittedMetadata?.(submission)
    options.setReadingCoachOpen(false)
    for (const [id, value] of Object.entries(submission?.answers || {})) options.assignAnswer(id, value)
    await nextTick()
    options.syncDomAnswers()
    options.setReadOnlyDomControls(true)
    options.restoreHighlightsFromRecords(submission?.highlights || submission?.analysisArtifacts?.highlights
      || resolveSource(options.highlightSnapshot) || [])
    const completedDuration = Number(submission?.duration ?? durationSec)
    options.setPracticeTimerElapsedSeconds(Number.isFinite(completedDuration) ? Math.max(0, completedDuration) : durationSec)
  }

  async function submitAnswers(whole = false, auto = false) {
    if (!canSubmit()) {
      return
    }
    options.submitting.value = true
    options.submitError.value = ''
    if (options.suiteSubmitFailed) options.suiteSubmitFailed.value = false
    options.snapshotMessage.value = ''
    options.flushActiveQuestionVisit()
    const wasRunning = Boolean(options.unansweredInSet
      && (options.getPracticeTimerSnapshot() as { running?: boolean } | undefined)?.running)
    options.stopPracticeTimer()
    try {
      if (options.flushDraft && !await options.flushDraft()) {
        if (!activeSuiteSessionId()) options.startPracticeTimer()
        return
      }
      if (options.flushHighlightWrites && !await options.flushHighlightWrites()) {
        throw new Error(t('reading.highlights-and-selection-notes-haven-t'))
      }
      if (activeSuiteSessionId()) {
        // Counted after the flush, so the saved draft holds the latest answers.
        const open = auto ? 0 : options.unansweredInSet?.(whole)
        if (open && !window.confirm(t('listening.suite-unanswered', { p0: open }))) {
          if (wasRunning) options.startPracticeTimer()
          return
        }
        await submitWorkflow(whole)
        return
      }
      if (!isTauriRuntime()) throw new Error('reading submission requires the Tauri runtime')
      const currentAsset = asset()
      const timerSnapshot = options.getPracticeTimerSnapshot()
      const durationSec = options.resolvePracticeTiming(1, timerSnapshot).duration
      const attempt = {
        assetId: currentAsset.id,
        assetRevision: currentAsset.schemaVersion ?? null,
        assetFingerprint: currentAsset.fingerprint || null,
        answers: options.snapshotAnswerMap(),
        markedQuestions: [...(resolveSource(options.markedQuestions) || [])],
        revisions: options.buildRevisions?.(),
        questionTimeline: options.buildPersistedQuestionTimeline(),
        durationMs: Math.round((durationSec || 0) * 1000),
        titleSnapshot: currentAsset.title || currentAsset.name || null
      }
      if (isEndlessMode() && activeEndlessSessionId()) {
        const { result } = await tauriSubmitEndless({
          ...attempt, sessionId: activeEndlessSessionId(), timerSnapshot
        })
        await showSubmission(mapTauriSubmissionToUi(result?.submission, {
          ...attempt, durationSec, source: 'tauri-endless'
        }), durationSec)
        await scheduleEndlessNext(result?.nextAssetId || result?.session?.currentAssetId || null)
        return
      }
      let attemptId = options.getAttemptId()
      if (!attemptId) {
        attemptId = options.newAttemptId()
        options.setAttemptId(attemptId)
      }
      const result = await options.submitSingleAttempt({ ...attempt, attemptId })
      options.submission.value = result.submission
      await openSubmittedReview()
    } catch (submitFailure: any) {
      try {
        if (!whole && options.suiteSession.value && options.practiceSuite.partSubmitted.value && !options.submission.value) {
          options.submitting.value = false
          const failure = await options.router.replace(options.practiceSuite.location(options.practiceSuite.index.value))
          if (!failure) return
        }
      } catch { /* Keep the saved draft available for an explicit retry. */ }
      console.error('提交阅读练习失败:', submitFailure)
      if (activeSuiteSessionId() && options.suiteSubmitFailed) options.suiteSubmitFailed.value = whole ? 'whole' : true
      const message = typeof submitFailure === 'string' ? submitFailure : submitFailure?.message
      options.submitError.value = message
        ? t('reading.reading-submission-failed', { p0: (message) })
        : t('reading.reading-submission-failed-try-again-later')
      if (!reviewMode() && !activeSuiteSessionId()) {
        options.startPracticeTimer()
      }
    } finally {
      options.submitting.value = false
    }
  }

  async function ensureMemorizeSession(isCurrent: () => boolean = () => true) {
    const currentAsset = asset()
    if (!isMemorizeMode() || options.activeMemorizeAttemptId.value || !currentAsset?.id || !isTauriRuntime()) {
      return
    }
    const { session } = await tauriCreateMemorize({
      assetId: String(currentAsset.id),
      titleSnapshot: currentAsset.title || null
    })
    if (!isCurrent() || !isMemorizeMode() || asset()?.id !== currentAsset.id) return
    const attemptId = String(session?.attempt?.id || '').trim()
    if (!attemptId) throw new Error('memorize session missing attempt id')
    options.activeMemorizeAttemptId.value = attemptId
    const querySource = resolveSource(options.routeQuerySource) || {}
    await options.router.replace({
      name: 'PracticeReading',
      params: { assetId: currentAsset.id },
      query: {
        ...querySource,
        mode: 'memorize',
        practiceMode: 'memorize',
        memorizeAttemptId: attemptId
      }
    })
  }

  async function finishActiveMemorizeSession() {
    const attemptId = options.activeMemorizeAttemptId.value
    if (!attemptId || !isTauriRuntime()) return true
    if (memorizeFinishRequested) return false
    memorizeFinishRequested = true
    try {
      await tauriFinishMemorize(attemptId)
      return true
    } catch (error) {
      memorizeFinishRequested = false
      console.warn('finish memorize session failed', error)
      return false
    }
  }

  async function handleResetButton() {
    if (isMemorizeMode()) {
      const finished = await finishActiveMemorizeSession()
      if (!finished) {
        options.submitError.value = t('reading.could-not-exit-memorisation-your-current')
        return
      }
      options.router.push({
        name: 'PracticeReading',
        params: { assetId: asset()?.id },
        query: activeSuiteSessionId() ? { suiteSessionId: activeSuiteSessionId() } : {}
      })
      return
    }
    if (resolveSource(options.canRecycleSubmittedAttempt)) {
      await options.recycleSubmittedAttempt?.()
      return
    }
    options.resetAnswers?.()
    options.restoreHighlightsFromRecords(resolveSource(options.highlightSnapshot) || [])
  }

  async function handlePrimaryButton() {
    if (isMemorizeMode()) {
      await handleLeave()
      return
    }
    await submitAnswers()
  }

  return {
    clearEndlessTimer,
    scheduleEndlessNext,
    goToNextEndlessAsset,
    stopEndlessMode,
    handleLeave,
    reconcileEndlessRoute,
    submitAnswers,
    openCompletedSuiteReview,
    openSubmittedReview,
    ensureMemorizeSession,
    finishActiveMemorizeSession,
    handleResetButton,
    handlePrimaryButton
  }
}

export default useReadingModeFlow
