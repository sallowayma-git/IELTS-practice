import { t } from '../../i18n/index.js'
import { computed, ref } from 'vue'
import { useReadingTimer } from '@/modules/practice-reading/useReadingTimer'
import { usePracticeSuite } from '../practice-library/usePracticeSuite.js'

/**
 * Bind the shared suite workflow and timer to the listening exam and review.
 */
export function useListeningSuite({ suiteId, assetId, reviewMode, ready, onExpired }) {
  const session = ref(null)
  const timer = useReadingTimer({
    enabled: computed(() => Boolean(session.value) && !reviewMode() && ready()),
    activeSuiteSessionId: suiteId,
    suiteTimerSource: () => session.value?.timer,
    onAutoSubmit: onExpired
  })

  const suite = usePracticeSuite({ activity: 'listening', suiteId: () => suiteId, assetId, session,
    readTimer: timer.getPracticeTimerSnapshot })
  const { sequence, passages, index, active, simulation, partSubmitted, canOpen, location, completedRoute } = suite
  const attemptId = computed(() => suite.entry.value?.attemptId || `listening-${suiteId}-p${index.value + 1}`)

  // Where practising this part has to go instead, or null to stay.
  function redirect() {
    if (session.value.status === 'completed') return completedRoute()
    if (partSubmitted.value) return location(index.value)
    if (!active.value) throw new Error(t('listening.suite-ended'))
    if (sequence.value.some(item => item.assetVersionUnavailable)) throw new Error(t('reading.the-older-version-of-this-set'))
    if (session.value.workflow && !simulation.value && index.value !== session.value.currentIndex) {
      throw new Error(t('reading.resume-the-current-passage-from-the'))
    }
    return null
  }

  const unanswered = () => (simulation.value ? sequence.value.map((_, i) => i) : [index.value])
    .filter(i => sequence.value[i].status !== 'submitted')
    .reduce((count, i) => count + Math.max(0, (passages.value[i]?.questionCount || 0) - (passages.value[i]?.answeredCount || 0)), 0)

  // The bottom nav: one section per suite part, the open one showing its own questions.
  const navSections = currentIds => sequence.value.map((_, i) => ({
    section: i + 1,
    questionIds: i === index.value ? currentIds : Object.keys(passages.value[i]?.displayMap || {})
  }))
  const partSummaries = computed(() => Object.fromEntries(sequence.value.map((item, i) => {
    const work = passages.value[i]
    return [`p${i + 1}`, {
      answeredCount: item.status === 'submitted' ? work?.questionCount : work?.answeredCount,
      total: work?.questionCount,
      displayMap: work?.displayMap,
      link: canOpen(i) ? { index: i } : null
    }]
  })))

  return { ...suite, attemptId, timer, partSummaries, redirect, unanswered, navSections }
}
