import { t, formatUiDate } from '../../i18n/index.js'
import { APP_SLUG } from '../../config/branding.js'
import { computed, ref } from 'vue'
import { hasReadingPracticePayload } from './readingAssetCore'
import { normalizeCategory } from './browseFilters.js'
import { libraryFailureMessage } from './libraryFailure'
import { useReadingHistory } from './useReadingHistory'
import { useReadingLibrary } from './useReadingLibrary'

/**
 * Reading library status plus the native archive export/import, for the
 * 设置 → 数据 → 数据管理 dialog. The library index and archives are owned by
 * Rust/SQLite; this only reads them and reports what happened.
 */
export function useReadingDataTools() {
  const { loadReadingAssets } = useReadingLibrary()
  const { exportReadingHistoryArchive, importReadingHistoryArchive } = useReadingHistory()

  const assets = ref([])
  const loadedAt = ref(null)
  const loading = ref(false)
  const busy = ref(false)
  const message = ref({ type: '', text: '' })

  const counts = computed(() => {
    if (!loadedAt.value) return null
    const parts = { P1: 0, P2: 0, P3: 0 }
    for (const asset of assets.value) {
      const categories = asset.parts?.length ? asset.parts : [normalizeCategory(asset.category)]
      for (const key of Object.keys(parts)) if (categories.includes(key)) parts[key]++
    }
    return {
      total: assets.value.length, parts,
      html: assets.value.filter(hasReadingPracticePayload).length,
      pdf: assets.value.filter(asset => asset?.pdfOnly).length
    }
  })

  const summary = computed(() => {
    if (!loadedAt.value) return loading.value ? t('reading.loading-3') : t('reading.not-loaded')
    const { html, pdf } = counts.value
    return t('reading.passages-html-pdf-last-loaded', { p0: (assets.value.length), p1: (html), p2: (pdf), p3: (formatUiDate(loadedAt.value, { dateStyle: 'medium', timeStyle: 'short' })) })
  })

  function report(type, text) {
    message.value = { type, text }
  }

  async function reload() {
    loading.value = true
    try {
      const result = await loadReadingAssets()
      if (!Array.isArray(result?.data)) throw new Error('reading library returned no asset list')
      assets.value = result.data
      loadedAt.value = new Date()
      return true
    } catch (error) {
      loadedAt.value = null
      console.error('读取阅读题库失败:', error)
      report('error', libraryFailureMessage(t('reading.could-not-load-the-reading-library-3'), error))
      return false
    } finally {
      loading.value = false
    }
  }

  async function reloadWithNotice() {
    if (await reload()) report('success', t('reading.reloaded-the-local-library-index'))
  }

  async function exportArchive() {
    if (busy.value) return
    busy.value = true
    try {
      const archive = requireReadingArchiveExport(await exportReadingHistoryArchive())
      downloadJsonFile(`${APP_SLUG}-reading-practice-export-${new Date().toISOString().slice(0, 10)}.json`, archive)
      report('success', t('reading.exported-reading-records', { p0: (archive.count) }))
    } catch (error) {
      console.error('导出阅读记录失败:', error)
      report('error', libraryFailureMessage(t('reading.export-failed'), error))
    } finally {
      busy.value = false
    }
  }

  async function importArchiveFromInput(event) {
    const input = event?.target
    const file = input?.files?.[0]
    if (!file || busy.value) return
    busy.value = true
    try {
      const payload = JSON.parse(await file.text())
      const result = requireCommittedReadingArchiveImport(await importReadingHistoryArchive(payload))
      report('success', t('reading.imported-reading-records', { p0: (result?.imported || result?.importedCount || 0) }))
      return true
    } catch (error) {
      console.error('导入阅读记录失败:', error)
      report('error', libraryFailureMessage(t('reading.import-failed'), error, t('reading.check-the-json-file')))
    } finally {
      busy.value = false
      if (input) input.value = ''
    }
  }

  return { counts, summary, loading, busy, message, reload, reloadWithNotice, exportArchive, importArchiveFromInput }
}

function downloadJsonFile(filename, payload) {
  const blob = new Blob([JSON.stringify(payload, null, 2)], { type: 'application/json;charset=utf-8' })
  const url = URL.createObjectURL(blob)
  const link = document.createElement('a')
  link.href = url
  link.download = filename
  document.body.appendChild(link)
  link.click()
  document.body.removeChild(link)
  window.setTimeout(() => URL.revokeObjectURL(url), 0)
}

function requireReadingArchiveExport(value) {
  const archive = value && typeof value === 'object' ? value : null
  const count = Number(archive?.count)
  if (archive?.activity === 'reading' && Array.isArray(archive.submissions) && Number.isInteger(count) && count === archive.submissions.length) {
    return archive
  }
  const error = new Error(t('reading.reading-export-returned-an-incomplete-local'))
  error.code = 'reading.archive_export_failed'
  throw error
}

function requireCommittedReadingArchiveImport(result) {
  const failed = Number(result?.failed ?? result?.failedCount ?? 0)
  if (result?.committed === true && failed === 0) return result
  const report = Array.isArray(result?.report) ? result.report : []
  const error = new Error(report[0]?.message || t('reading.import-was-not-submitted-your-existing'))
  error.code = 'reading.archive_import_failed'
  error.importResult = result
  throw error
}
