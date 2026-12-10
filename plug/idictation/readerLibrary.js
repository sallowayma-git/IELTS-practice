import { t } from '../../apps/writing-vue/src/i18n/index.js'
import { computed, ref } from 'vue'
import { idictation } from '@/api/idictation.js'

export const readerRows = ref([])
export const readerBusy = ref(false)
export const readerError = ref('')
export const readerTrack = ref('a')
export const readerBook = ref(21)
export const readerPage = ref(1)
export const readerTotal = ref(0)
export const readerPageSize = ref(24)
let generation = 0

export function resetReaderLibrary() {
  generation++
  readerRows.value = []
  readerBusy.value = false
  readerError.value = ''
  readerPage.value = 1
  readerTotal.value = 0
}

export async function loadReaderCatalog(page = 1) {
  if (readerBusy.value) return
  const current = ++generation
  readerBusy.value = true
  readerError.value = ''
  readerRows.value = []
  readerTotal.value = 0
  try {
    const result = await idictation.readerCatalog(readerTrack.value, readerBook.value, page)
    if (current !== generation) return
    readerRows.value = result.items
    readerPage.value = result.page
    readerTotal.value = result.total
    readerPageSize.value = result.pageSize
  } catch (error) {
    if (current === generation) readerError.value = error?.message || String(error)
  } finally {
    if (current === generation) readerBusy.value = false
  }
}

export const readerCards = computed(() => readerRows.value.map(row => ({
  ...row, documentId: row.id, id: `idictation:reader:${row.id}`, provider: 'idictation',
  source: '爱听写', activity: 'reading', category: `P${row.part}`, practiceKind: 'material',
  sourceTags: [t('providers.idictation.cambridge', { p0: (row.book), p1: (row.track.toUpperCase()) }), `Test ${row.test}`, t('providers.idictation.intensive-reading')],
})))

export async function openReader(asset) {
  const current = generation
  const assetId = await idictation.openReader(asset.documentId)
  if (current !== generation) throw new Error(t('providers.idictation.the-reading-catalogue-changed-choose-an-article'))
  return { name: 'PracticeReading', params: { assetId } }
}
