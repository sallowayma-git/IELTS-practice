import { t, formatUiDate, formatUiError } from '@/i18n/index.js'
import { computed, ref } from 'vue'
import { getBackupStatus, pickBackupMirrorDir, setBackupMirrorDir } from '@/api/settings-repository.js'

export const CORRUPT_WARNING = computed(() => t('backup.the-database-appears-damaged-atlas-opened-it-2'))

export function isDamaged(status) {
  return !!status && (status.integrity === 'corrupt' || status.readOnly === true)
}

export function formatSnapshotTime(snapshot) {
  if (!snapshot?.createdAt) return t('backup.none-yet')
  const date = new Date(snapshot.createdAt)
  return Number.isNaN(date.getTime()) ? snapshot.createdAt : formatUiDate(date, { dateStyle: 'medium', timeStyle: 'medium' })
}

/** Data-protection status for the settings "自动保护" row. */
export function useBackupStatus() {
  const status = ref(null)
  const loadError = ref('')
  const mirrorError = ref('')
  const mirrorBusy = ref(false)

  async function reload() {
    loadError.value = ''
    try {
      status.value = await getBackupStatus()
    } catch (error) {
      loadError.value = t('backup.could-not-read-data-safety-status') + ' ' + formatUiError(error)
    }
  }

  async function changeMirror(change) {
    if (mirrorBusy.value) return
    mirrorBusy.value = true
    mirrorError.value = ''
    try {
      status.value = await change()
    } catch (error) {
      mirrorError.value = t('backup.could-not-set-the-mirror-folder') + ' ' + formatUiError(error)
    } finally {
      mirrorBusy.value = false
    }
  }

  const pickMirror = () => changeMirror(pickBackupMirrorDir)
  const disableMirror = () => changeMirror(() => setBackupMirrorDir(null))

  return { status, loadError, mirrorError, mirrorBusy, reload, pickMirror, disableMirror }
}
