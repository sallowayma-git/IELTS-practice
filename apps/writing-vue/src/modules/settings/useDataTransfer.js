import { t, formatUiDate, formatUiError, formatUiNumber } from '@/i18n/index.js'
import { restoreAppearancePreferences } from '@/composables/appearance.js'
import { ref } from 'vue'
import { createBackup, createRestorePoint, importBackupPath, listBackups, pickBackupImportPath } from '@/api/settings-repository.js'
import { useSettingsConfirm } from './useSettingsConfirm.js'

export function formatPointTime(point) {
  const value = point?.createdAt || point?.modifiedAt || point?.modified_at
  return formatUiDate(value, { dateStyle: 'medium', timeStyle: 'short', hourCycle: 'h23' }) || t('settings.unknown-time')
}

/** What saved each restore point, by the source the host names. */
const POINT_SOURCES = {
  manual: 'settings.manual-point',
  export: 'settings.manual-export',
  daily: 'settings.automatically-saved',
  restore: 'settings.saved-before-import',
  import: 'settings.saved-before-import',
  migrate: 'settings.saved-before-update'
}

export function pointSource(point) {
  return t(POINT_SOURCES[point?.source] || 'settings.saved-before-change')
}

function transferError(error, importing = false) {
  if (error?.code !== 'backup.too_large') return formatUiError(error)
  return importing ? t('settings.large-backup-import') : t('settings.large-backup-export')
}

function missingReadingNotice(report) {
  const ids = report?.unavailableReadingAssets
  if (!Array.isArray(ids) || !ids.length) return ''
  return t('settings.missing-reading-versions', { count: ids.length, examples: ids.slice(0, 3).join(', ') })
}

/** "练习 3 → 5，作文 …" from the dry run's per-class counts. */
function describeRestoreDelta(report) {
  const delta = report?.delta
  if (!delta) return t('settings.current-statistics-unavailable')
  return [
    [t('settings.practices'), 'attempts'],
    [t('settings.writing-scores'), 'essays'],
    [t('settings.coach-messages'), 'coachMessages'],
    [t('settings.memories'), 'memories']
  ]
    .map(([label, key]) => `${label} ${formatUiNumber(delta.current?.[key] ?? 0)} → ${formatUiNumber(delta.incoming?.[key] ?? 0)}`)
    .join(' · ')
}

/**
 * EVO restores replace data. Atlas and PASSAGE history imports append only.
 */
export function useDataTransfer({ appVersion, onRestored }) {
  const confirm = useSettingsConfirm()
  const busy = ref(false)
  const points = ref([])
  const pointsError = ref('')
  const loadingPoints = ref(false)
  let request = 0
  const message = ref({ type: 'info', text: '' })

  const notify = (type, text) => { message.value = { type, text } }

  async function refreshPoints() {
    const id = ++request
    loadingPoints.value = true
    pointsError.value = ''
    try {
      const { items } = await listBackups()
      if (id !== request) return
      points.value = Array.isArray(items) ? items : []
    } catch (error) {
      if (id !== request) return
      pointsError.value = t('settings.could-not-read-restore-points-2') + ' ' + formatUiError(error)
      points.value = []
    } finally {
      if (id === request) loadingPoints.value = false
    }
  }

  async function savePoint() {
    if (busy.value) return
    busy.value = true
    try {
      await createRestorePoint()
      notify('success', t('settings.point-saved'))
    } catch (error) {
      notify('error', t('settings.point-failed') + ' ' + transferError(error))
    } finally {
      busy.value = false
    }
  }

  async function exportData() {
    if (busy.value) return
    busy.value = true
    try {
      const result = await createBackup(appVersion() || '0.1.0')
      notify('success', result.path ? t('settings.exported-to', { p0: (result.path) }) : t('settings.data-exported'))
    } catch (error) {
      notify('error', t('settings.export-failed') + ' ' + transferError(error))
    } finally {
      busy.value = false
    }
  }

  // Runs even when the preference reload after the import fails: the data was replaced either way.
  async function afterRestore(report) {
    await refreshPoints()
    onRestored?.()
    const attempts = report.attemptImported ?? report.attempt_imported ?? 0
    const settings = report.settingsImported ?? report.settings_imported ?? 0
    const summary = t('settings.data-replaced-practices-settings-the-export-contains', { p0: (attempts), p1: (settings) })
    notify('success', [summary, missingReadingNotice(report)].filter(Boolean).join(' '))
  }

  async function commitImport(grantId, ...plans) {
    try {
      const { report } = await importBackupPath(grantId, false, ...plans)
      if (report?.ok === false) throw new Error(report.errors?.join('; ') || t('settings.import-failed-2'))
      return report
    } catch (error) {
      // Failed commits also consume the grant. The next preview needs a fresh one.
      await refreshPoints()
      if (error?.code === 'backup.preview_changed') throw new Error(t('settings.restore-preview-changed'))
      throw error
    }
  }

  async function applyRestore(grantId, restorePlanId) {
    await restoreAppearancePreferences(async () => {
      const report = await commitImport(grantId, null, restorePlanId)
      if (!report?.ok || report.dryRun) throw new Error(t('settings.import-failed-2'))
      return report
    }, afterRestore)
  }

  function previewHistory(grantId, label, opener, report) {
    const { ready, duplicate, conflict, skipped, historyOnly } = report.counts
    const summary = t('settings.atlas-counts', { ready, duplicate, conflict, skipped, historyOnly })
    if (!ready) return notify('info', summary)
    confirm({
      title: t('settings.atlas-title', { format: report.format }),
      message: [label, summary, t('settings.atlas-append')].join('\n'),
      danger: false,
      opener,
      confirmLabel: t('settings.atlas-confirm', { ready }),
      onConfirm: async () => {
        const result = await commitImport(grantId, report.atlasPlanId)
        if (!result?.appended) throw new Error(t('settings.import-failed-2'))
        await refreshPoints()
        onRestored?.()
        notify('success', t('settings.atlas-success', { count: result.appended.imported }))
      }
    })
  }

  async function previewAndConfirm({ grantId, label }, opener) {
    if (!grantId) throw new Error(t('settings.file-access-is-unavailable'))
    const { report } = await importBackupPath(grantId, true)
    if (report?.atlasPlanId) return previewHistory(grantId, label, opener, report)
    if (!report?.ok || !report.restorePlanId) throw new Error(report?.errors?.join('; ') || t('settings.file-validation-failed'))
    const secretRefs = report?.secretRefsImported ?? report?.secret_refs_imported ?? 0
    const warnings = Array.isArray(report?.warnings)
      ? [...new Set(report.warnings.filter(Boolean).map(warning => formatUiError(warning, 'native.restore-warning')))] : []
    confirm({
      title: t('settings.import-and-replace-all-current-data'),
      message: [
        label,
        t('settings.import-replaces-all-data-on-this-device'),
        t('settings.current-incoming', { p0: (describeRestoreDelta(report)) }),
        missingReadingNotice(report),
        secretRefs > 0 ? t('settings.api-key-references', { p0: (secretRefs) }) : '',
        t('settings.atlas-saves-your-current-data-before-replacing'),
        warnings.length ? `\n${warnings.join('\n')}` : ''
      ].filter(Boolean).join('\n'),
      keyword: t('settings.confirm-import'),
      confirmLabel: t('settings.confirm-import'),
      opener,
      onConfirm: () => applyRestore(grantId, report.restorePlanId)
    })
  }

  async function guardedPreview(describe) {
    if (busy.value) return
    // `busy` disables the trigger, and a disabled control drops focus; remember it now.
    const opener = document.activeElement
    busy.value = true
    try {
      const target = await describe()
      if (target) await previewAndConfirm(target, opener)
      else notify('info', t('settings.file-selection-canceled'))
    } catch (error) {
      notify('error', t('settings.import-check-failed') + ' ' + transferError(error, true))
    } finally {
      busy.value = false
    }
  }

  const importFromFile = () => guardedPreview(async () => {
    const grant = await pickBackupImportPath()
    if (!grant) return null
    return { grantId: String(grant.grantId || '').trim(), label: t('settings.file', { p0: (grant.displayPath || t('settings.authorized-backup-file')) }) }
  })

  const restoreToPoint = (point) => guardedPreview(async () => ({
    grantId: String(point?.grantId || '').trim(),
    label: t('settings.restore-point', { p0: (formatPointTime(point)), p1: (pointSource(point)) })
  }))

  return { busy, points, pointsError, loadingPoints, savePoint, message, notify, refreshPoints, exportData, importFromFile, restoreToPoint }
}
