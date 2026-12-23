import { computed, ref } from 'vue'
import { t } from '../../i18n/index.js'
import { SUITE_PARTS, isSuiteCandidate } from './listeningSuite.js'
import { startSuite } from '../practice-library/startSuite.js'

const LISTENING_SUITE_FLOW_KEY = 'listening_suite_flow_mode'

const FLOW_OPTIONS = [
  { value: 'simulation', get label() { return t('reading.exam-mode') }, get description() { return t('listening.suite-exam-mode-description') } },
  { value: 'classic', get label() { return t('reading.classic-mode') }, get description() { return t('listening.suite-classic-mode-description') } },
  { value: 'stationary', get label() { return t('reading.review-mode') }, get description() { return t('listening.suite-review-mode-description') } }
]

const SCOPE_OPTIONS = [
  { value: 'all', get label() { return t('listening.suite-random') } },
  { value: 'custom', get label() { return t('reading.build-a-set') } }
]

/** The listening full test: the same three flows as reading, random or picked part by part. */
export function useListeningSuiteStart({ cards, connected, syncing, preferences, router }) {
  const open = ref(false)
  const flowMode = ref('classic')
  const scope = ref('all')
  const busy = ref(false)
  const error = ref('')
  // null, or the part picks while the learner is building a set in the library.
  const draft = ref(null)
  const pending = {}

  const blocker = computed(() => {
    if (syncing.value && !cards.value.length) return t('listening.suite-library-loading')
    if (!connected.value) return t('listening.suite-login-required')
    const missing = SUITE_PARTS.filter(part => !cards.value.some(card => isSuiteCandidate(card) && card.parts[0] === part))
    return missing.length ? t('listening.suite-missing-parts', { p0: missing.join(' / ') }) : ''
  })
  const ready = computed(() => SUITE_PARTS.every(part => draft.value?.[part]))

  function openSelector() {
    const saved = preferences.get(LISTENING_SUITE_FLOW_KEY, 'classic')
    flowMode.value = FLOW_OPTIONS.some(option => option.value === saved) ? saved : 'classic'
    error.value = ''
    open.value = true
  }

  function close() {
    if (!busy.value) open.value = false
  }

  function selectFlow(mode) {
    if (busy.value || blocker.value) return
    flowMode.value = mode
    if (scope.value !== 'custom') return start([])
    draft.value ||= {}
    open.value = false
  }

  function pick(card) {
    if (!busy.value && draft.value && isSuiteCandidate(card)) draft.value = { ...draft.value, [card.parts[0]]: card }
  }

  function remove(part) {
    if (busy.value || !draft.value) return
    const next = { ...draft.value }
    delete next[part]
    draft.value = next
  }

  function cancel() {
    if (busy.value) return
    draft.value = null
    error.value = ''
  }

  function confirm() {
    if (!ready.value) return
    return start(SUITE_PARTS.map(part => ({ provider: 'jiufen', assetId: draft.value[part].unitId, part, title: draft.value[part].title })))
  }

  async function start(selections) {
    if (busy.value) return
    busy.value = true
    error.value = ''
    const mode = flowMode.value
    try {
      await startSuite(pending, {
        activity: 'listening', router, flowMode: mode, sourceScope: 'imported', randomProvider: 'jiufen', selections,
        onStarted: () => preferences.set(LISTENING_SUITE_FLOW_KEY, mode)
      })
      draft.value = null
      open.value = false
    } catch (failure) {
      error.value = failure?.message || String(failure)
    } finally {
      busy.value = false
    }
  }

  return {
    open, flowMode, scope, busy, error, blocker, draft, ready,
    flowOptions: FLOW_OPTIONS, scopeOptions: SCOPE_OPTIONS,
    openSelector, close, selectFlow, pick, remove, cancel, confirm
  }
}
