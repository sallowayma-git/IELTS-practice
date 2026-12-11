import { t } from '../../i18n/index.js'
import { nextTick, unref, type MaybeRefOrGetter, type Ref } from 'vue'
import type { Router } from 'vue-router'
import { isTauriRuntime } from '@/api/tauri-bridge.js'
import { suiteWorkflow } from '@/api/suite-workflow.js'
import {
  cancelEndless as tauriCancelEndless,
  createMemorize as tauriCreateMemorize,
  finishMemorize as tauriFinishMemorize,
  getEndless as tauriGetEndless,
  getSuite as tauriGetSuite,
  submitEndless as tauriSubmitEndless,
  submitSuitePassage as tauriSubmitSuitePassage
} from '@/api/modes-repository.js'
import {
  buildEndlessNextRoute,
  buildSuiteReviewNavigationTarget,
  findNextActiveSuitePassage,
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
  suiteAutoAdvance: MaybeRefOrGetter<boolean>
  suiteSequence: MaybeRefOrGetter<any[]>
  currentSuitePassageIndex: MaybeRefOrGetter<number>
  returnRoute: MaybeRefOrGetter<any>
  getAttemptId: () => string
  setAttemptId: (id: string) => void
  newAttemptId: () => string
  submitSingleAttempt: (input: Record<string, unknown>) => Promise<{ submission: any }>
  snapshotAnswerMap: () => Record<string, unknown>
  markedQuestions: MaybeRefOrGetter<string[]>
  interactionCount: MaybeRefOrGetter<number>
  snapshotHighlights: () => unknown[]
  flushHighlightWrites?: () => Promise<boolean>
  highlightSnapshot: MaybeRefOrGetter<unknown[]>
  buildQuestionTimelineLite: () => any[]
  buildPersistedQuestionTimeline: (timeline?: any[]) => any[]
  getPracticeTimerSnapshot: () => unknown
  resolvePracticeTiming: (factor: number, timerSnapshot: unknown) => {
    startTimeMs: number
    endTimeMs: number
    effectiveEndTimeMs: number
    duration: number
  }
  getCurrentScrollY: () => number
  flushActiveQuestionVisit: () => void
  stopPracticeTimer: () => void
  flushDraft?: () => Promise<boolean>
  beforeSubmitSimulation?: () => Promise<void>
  startPracticeTimer: () => void
  setPracticeTimerElapsedSeconds: (seconds: number) => void
  assignAnswer: (questionId: string, value: unknown) => void
  syncDomAnswers: () => void
  setReadOnlyDomControls: (readonly: boolean) => void
  restoreHighlightsFromRecords: (records?: unknown[]) => void
  setReadingCoachOpen: (open: boolean) => void
  resetAnswers?: () => void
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

  function findNextSuitePassage() {
    const session = resolveSource(options.suiteSession)
    return findNextActiveSuitePassage(
      session?.sequence,
      asset()?.id,
      Number(session?.currentIndex ?? -1)
    )
  }

  function findSuiteReviewNavigationTarget(direction: 'prev' | 'next') {
    return buildSuiteReviewNavigationTarget({
      direction,
      currentIndex: Number(resolveSource(options.currentSuitePassageIndex) || 0),
      sequence: resolveSource(options.suiteSequence) || [],
      suiteSessionId: activeSuiteSessionId()
    })
  }

  function navigateSuiteReview(direction: 'prev' | 'next') {
    const target = findSuiteReviewNavigationTarget(direction)
    if (target) {
      options.router.push(target)
    }
  }

  async function openCompletedSuiteReview() {
    const sessionId = activeSuiteSessionId()
    if (!sessionId || options.leaving.value || resolveSource(options.suiteSession)?.status !== 'completed') return
    options.leaving.value = true
    options.submitError.value = ''
    try {
      const failure = await options.router.replace({
        name: 'PracticeReadingSuiteReview',
        params: { sessionId },
        query: { suiteSessionId: sessionId }
      })
      if (failure) throw failure
    } catch (failure) {
      console.warn('打开已提交套题复盘失败:', failure)
      options.submitError.value = t('reading.full-set-answers-were-saved-review')
    } finally {
      options.leaving.value = false
    }
  }

  async function maybeAdvanceSuitePassage() {
    const sessionId = activeSuiteSessionId()
    if (!sessionId) return
    const session = resolveSource(options.suiteSession)
    if (session?.status === 'completed') {
      await openCompletedSuiteReview()
      return
    }
    const automatic = session?.flowMode === 'classic' || (!session?.workflow && session?.flowMode === 'simulation')
    if (!automatic) return
    const nextPassage = findNextSuitePassage()
    if (!nextPassage?.assetId) {
      return
    }
    options.submitting.value = false
    await options.router.replace({
      name: 'PracticeReading',
      params: { assetId: nextPassage.assetId },
      query: { suiteSessionId: sessionId, suiteContinue: '1' }
    })
  }

  function snapshotSubmission() {
    // Submission truth lives in SQLite via reading session APIs; no Web Storage mirror.
  }

  function clearSubmissionSnapshot() {
    // No-op: sessionStorage submission cache removed.
  }

  async function recoverSuiteSubmission() {
    if (!activeSuiteSessionId() || !isTauriRuntime()) return false
    const { session } = await tauriGetSuite(activeSuiteSessionId())
    const entry = session?.sequence?.find((item: any) => item.assetId === asset()?.id)
    if (session?.status !== 'completed' && entry?.status !== 'submitted') return false
    options.suiteSession.value = session
    options.submitting.value = false
    options.submitError.value = ''
    if (session.status === 'completed') {
      await openCompletedSuiteReview()
    } else {
      // The page's leave guard uses the authoritative submitted entry. Load a
      // real review DTO on the destination instead of fabricating one here.
      await options.router.replace({ name: 'PracticeReadingReview', params: { assetId: entry.assetId, sessionId: entry.attemptId }, query: { suiteSessionId: activeSuiteSessionId() } })
    }
    return true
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

  async function submitAnswers() {
    if (!canSubmit()) {
      return
    }
    options.submitting.value = true
    options.submitError.value = ''
    options.snapshotMessage.value = ''
    options.flushActiveQuestionVisit()
    options.stopPracticeTimer()
    try {
      if (await recoverSuiteSubmission()) return
      if (options.flushDraft && !await options.flushDraft()) {
        if (!activeSuiteSessionId()) options.startPracticeTimer()
        return
      }
      const highlights = options.snapshotHighlights()
      if (options.flushHighlightWrites && !await options.flushHighlightWrites()) {
        throw new Error(t('reading.highlights-and-selection-notes-haven-t'))
      }
      const suite = resolveSource(options.suiteSession)
      if (suite?.workflow && suite.flowMode === 'simulation') {
        const sessionId = activeSuiteSessionId()
        await options.beforeSubmitSimulation?.()
        const completed = await suiteWorkflow.submit(sessionId)
        if (completed?.status !== 'completed') throw new Error(t('reading.full-set-submission-has-not-finished'))
        options.suiteSession.value = completed
        await openCompletedSuiteReview()
        return
      }
      const currentAsset = asset()
      const timerSnapshot = options.getPracticeTimerSnapshot()
      const timing = options.resolvePracticeTiming(1, timerSnapshot)
      const endTime = new Date(timing.endTimeMs).toISOString()
      const effectiveEndTime = new Date(timing.effectiveEndTimeMs).toISOString()
      const durationSec = timing.duration
      const answers = options.snapshotAnswerMap()
      const markedQuestions = [...(resolveSource(options.markedQuestions) || [])]
      const questionTimelineLite = options.buildQuestionTimelineLite()
      const attempt = {
        answers,
        markedQuestions,
        highlights,
        questionTimelineLite,
        interactionCount: Number(resolveSource(options.interactionCount) || 0),
        startTime: new Date(timing.startTimeMs).toISOString(),
        endTime,
        durationSec,
        timerSnapshot,
        effectiveEndTime,
        effectiveEndTimeMs: timing.effectiveEndTimeMs,
        scrollY: options.getCurrentScrollY()
      }
      let result: any = null
      if (isTauriRuntime() && activeSuiteSessionId()) {
        const suiteResult = await tauriSubmitSuitePassage({
          suiteId: activeSuiteSessionId(),
          assetId: currentAsset.id,
          assetRevision: currentAsset.schemaVersion ?? null,
          assetFingerprint: currentAsset.fingerprint || null,
          answers: attempt.answers,
          markedQuestions: attempt.markedQuestions,
          questionTimeline: options.buildPersistedQuestionTimeline(attempt.questionTimelineLite),
          durationMs: Math.round((durationSec || 0) * 1000),
          titleSnapshot: currentAsset.title || currentAsset.name || null,
          timerSnapshot: attempt.timerSnapshot || null
          ,idempotencyKey: `${activeSuiteSessionId()}:${currentAsset.id}:submit`
        })
        const rawSub = suiteResult.result && suiteResult.result.submission
        result = {
          submission: mapTauriSubmissionToUi(rawSub, {
            assetId: currentAsset.id,
            answers: attempt.answers,
            markedQuestions: attempt.markedQuestions,
            durationSec,
            source: 'tauri'
          }),
          suiteSession: (suiteResult.result && suiteResult.result.suiteSession) || null
        }
      } else if (isTauriRuntime() && isEndlessMode() && activeEndlessSessionId()) {
        const endlessResult = await tauriSubmitEndless({
          sessionId: activeEndlessSessionId(),
          assetId: currentAsset.id,
          assetRevision: currentAsset.schemaVersion ?? null,
          assetFingerprint: currentAsset.fingerprint || null,
          answers: attempt.answers,
          markedQuestions: attempt.markedQuestions,
          questionTimeline: options.buildPersistedQuestionTimeline(attempt.questionTimelineLite),
          durationMs: Math.round((durationSec || 0) * 1000),
          titleSnapshot: currentAsset.title || currentAsset.name || null,
          timerSnapshot: attempt.timerSnapshot || null
        })
        const rawSub = endlessResult.result && endlessResult.result.submission
        const nextId = endlessResult.result?.nextAssetId
          || endlessResult.result?.session?.currentAssetId
          || null
        result = {
          submission: mapTauriSubmissionToUi(rawSub, {
            assetId: currentAsset.id,
            answers: attempt.answers,
            markedQuestions: attempt.markedQuestions,
            durationSec,
            source: 'tauri-endless'
          }),
          endlessSession: endlessResult.result?.session || null,
          nextEndlessAssetId: nextId
        }
      } else if (isTauriRuntime()) {
        let attemptId = options.getAttemptId()
        if (!attemptId) {
          attemptId = options.newAttemptId()
          options.setAttemptId(attemptId)
        }
        const tauriResult = await options.submitSingleAttempt({
          attemptId,
          assetId: currentAsset.id,
          assetRevision: currentAsset.schemaVersion ?? null,
          assetFingerprint: currentAsset.fingerprint || null,
          answers: attempt.answers,
          markedQuestions: attempt.markedQuestions,
          questionTimeline: options.buildPersistedQuestionTimeline(attempt.questionTimelineLite),
          durationMs: Math.round((durationSec || 0) * 1000),
          titleSnapshot: currentAsset.title || currentAsset.name || null
        })
        options.submission.value = tauriResult.submission
        await openSubmittedReview()
        return
      } else {
        throw new Error('reading submission requires the Tauri runtime')
      }
      options.submission.value = result?.submission || null
      // The coach stays a button after submit so the results table is not covered.
      options.setReadingCoachOpen(false)
      options.suiteSession.value = result?.suiteSession || options.suiteSession.value
      if (options.submission.value?.answers) {
        Object.entries(options.submission.value.answers).forEach(([questionId, value]) => {
          options.assignAnswer(questionId, value)
        })
      }
      await nextTick()
      options.syncDomAnswers()
      options.setReadOnlyDomControls(true)
      options.restoreHighlightsFromRecords(
        options.submission.value?.highlights
        || options.submission.value?.analysisArtifacts?.highlights
        || resolveSource(options.highlightSnapshot)
        || []
      )
      const completedDuration = Number(options.submission.value?.duration ?? durationSec)
      options.setPracticeTimerElapsedSeconds(Number.isFinite(completedDuration) ? Math.max(0, completedDuration) : durationSec)
      snapshotSubmission()
      await maybeAdvanceSuitePassage()
      await scheduleEndlessNext(result?.nextEndlessAssetId || null)
    } catch (submitFailure: any) {
      try { if (await recoverSuiteSubmission()) return } catch { /* Keep the saved draft available for an explicit retry. */ }
      console.error('提交阅读练习失败:', submitFailure)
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
    findNextSuitePassage,
    findSuiteReviewNavigationTarget,
    navigateSuiteReview,
    maybeAdvanceSuitePassage,
    goToNextEndlessAsset,
    stopEndlessMode,
    handleLeave,
    reconcileEndlessRoute,
    snapshotSubmission,
    clearSubmissionSnapshot,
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
