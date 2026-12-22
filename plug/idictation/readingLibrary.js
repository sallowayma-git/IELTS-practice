import { t } from '../../apps/writing-vue/src/i18n/index.js'
import { computed, ref } from 'vue'
import { idictation, isIdictationReading } from '@/api/idictation.js'

export const readingBank = { name: 'PracticeLibrary', query: { view: 'browse', source: 'idictation-exam', part: 'all' } }
export const readingFrozen = state => state?.phase === 'prepared' || state?.phase === 'unknown'

const rows = ref([])
export const readingBusy = ref(false)
export const readingError = ref('')
let generation = 0
let openedForRoute = ''

export function resetReadingLibrary() {
  generation++
  openedForRoute = ''
  rows.value = []
  readingBusy.value = false
  readingError.value = ''
}

export async function loadReadingCatalog() {
  if (readingBusy.value) return
  const current = ++generation
  readingBusy.value = true
  readingError.value = ''
  rows.value = []
  try {
    const result = await idictation.readingCatalog()
    if (current === generation) rows.value = result
  } catch (error) {
    if (current === generation) readingError.value = error?.message || String(error)
  } finally {
    if (current === generation) readingBusy.value = false
  }
}

export const examCards = computed(() => rows.value.map(row => ({
  ...row, id: `idictation:reading:${row.testId}`, provider: 'idictation-exam',
  source: '爱听写', activity: 'reading', category: t('providers.idictation.full-test'), parts: ['P1', 'P2', 'P3'],
  sourceTags: [t('providers.idictation.cambridge-academic')],
})))

async function bindReading(asset) {
  const current = generation
  const expected = isIdictationReading(asset.id) ? asset.id : null
  const assetId = await idictation.openReading(expected ? null : asset.testId, expected)
  if (current !== generation || !isIdictationReading(assetId) || (expected && expected !== assetId)) {
    throw new Error(t('providers.idictation.the-practice-test-catalogue-changed-choose-a'))
  }
  return assetId
}

export async function openReading(asset) {
  const assetId = await bindReading(asset)
  openedForRoute = assetId
  return { name: 'PracticeReading', params: { assetId } }
}

export async function prepareReadingPractice(assetId) {
  const justOpened = openedForRoute === assetId
  openedForRoute = ''
  const state = await idictation.readingState(assetId)
  // Only reuse a just-authorized navigation while the host still owns that
  // session. Direct links and reloads establish it through the same provider.
  if (readingFrozen(state) || (justOpened && state.sessionReady)) return state
  await bindReading({ id: assetId })
  const current = await idictation.readingState(assetId)
  if (!current.sessionReady && !readingFrozen(current)) {
    throw new Error(t('providers.idictation.the-practice-test-catalogue-changed-choose-a'))
  }
  return current
}

export async function submitReadingPractice(input, state, submit, updateState) {
  if (readingFrozen(state)) await bindReading({ id: input.assetId })
  try {
    return await submit(input)
  } catch (failure) {
    const saved = await idictation.readingState(input.assetId, input.attemptId)
    if (saved.phase === 'completed' && saved.attemptId === input.attemptId) {
      // The completion transaction succeeded but the IPC result was lost.
      // Let the normal review route load the persisted attempt and score.
      return { submission: {
        assetId: input.assetId, attemptId: input.attemptId, recoveredDraftId: saved.recoveredDraftId || null
      } }
    }
    updateState(saved)
    throw failure
  }
}
