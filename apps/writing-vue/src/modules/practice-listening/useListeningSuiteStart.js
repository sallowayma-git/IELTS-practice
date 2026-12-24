import { t } from '../../i18n/index.js'
import { SUITE_PARTS, isSuiteCandidate } from './listeningSuite.js'
import { startSuite } from '../practice-library/startSuite.js'
import { useSuiteSetup } from '../practice-library/useSuiteSetup.js'

const LISTENING_SUITE_FLOW_KEY = 'listening_suite_flow_mode'

const FLOW_OPTIONS = [
  { value: 'simulation', get label() { return t('reading.exam-mode') }, get description() { return t('listening.suite-exam-mode-description') } },
  { value: 'classic', get label() { return t('reading.classic-mode') }, get description() { return t('listening.suite-classic-mode-description') } },
  { value: 'stationary', get label() { return t('reading.review-mode') }, get description() { return t('listening.suite-review-mode-description') } }
]

/** The listening full test: Jiufen sets only, random or picked part by part. */
export function useListeningSuiteStart({ cards, connected, syncing, preferences, router, onCustom }) {
  const pending = {}

  function blocker() {
    if (syncing.value && !cards.value.length) return t('listening.suite-library-loading')
    if (!connected.value) return t('listening.suite-login-required')
    const missing = SUITE_PARTS.filter(part => !cards.value.some(card => isSuiteCandidate(card) && card.parts[0] === part))
    return missing.length ? t('listening.suite-missing-parts', { p0: missing.join(' / ') }) : ''
  }

  function restore() {
    const saved = preferences.get(LISTENING_SUITE_FLOW_KEY, 'classic')
    return { mode: FLOW_OPTIONS.some(option => option.value === saved) ? saved : 'classic' }
  }

  function start({ mode, picks }) {
    const selections = picks.map(card => ({ provider: 'jiufen', assetId: card.unitId, part: card.parts[0], title: card.title }))
    return startSuite(pending, {
      activity: 'listening', router, flowMode: mode, sourceScope: 'imported', randomProvider: 'jiufen', selections,
      onStarted: () => preferences.set(LISTENING_SUITE_FLOW_KEY, mode)
    })
  }

  return useSuiteSetup({
    parts: SUITE_PARTS, partOf: card => card.parts[0], eligible: isSuiteCandidate,
    modes: FLOW_OPTIONS, blocker, restore, start, onCustom
  })
}
