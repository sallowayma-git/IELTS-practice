import { ref } from 'vue'
import { getBackupStatus, pickBackupMirrorDir, setBackupMirrorDir } from '@/api/settings-repository.js'

export const CORRUPT_WARNING = '数据库检测到损坏，已以只读方式打开以保护你的数据。请到 设置 → 数据安全 按步骤从备份恢复。'

export function isDamaged(status) {
  return !!status && (status.integrity === 'corrupt' || status.readOnly === true)
}

export function formatSnapshotTime(snapshot) {
  if (!snapshot?.createdAt) return '尚无'
  const date = new Date(snapshot.createdAt)
  return Number.isNaN(date.getTime()) ? snapshot.createdAt : date.toLocaleString()
}

/** Data-safety status for the settings "数据安全" section. */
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
      loadError.value = '数据安全状态读取失败：' + (error?.message || error)
    }
  }

  async function changeMirror(change) {
    if (mirrorBusy.value) return
    mirrorBusy.value = true
    mirrorError.value = ''
    try {
      status.value = await change()
    } catch (error) {
      mirrorError.value = '镜像目录设置失败：' + (error?.message || error)
    } finally {
      mirrorBusy.value = false
    }
  }

  const pickMirror = () => changeMirror(pickBackupMirrorDir)
  const disableMirror = () => changeMirror(() => setBackupMirrorDir(null))

  return { status, loadError, mirrorError, mirrorBusy, reload, pickMirror, disableMirror }
}
