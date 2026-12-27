package org.ielts.evo.android.ui

import androidx.lifecycle.*
import androidx.lifecycle.viewmodel.CreationExtras
import java.util.UUID
import kotlinx.coroutines.*
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.asStateFlow
import org.ielts.evo.android.data.*
import org.ielts.evo.android.domain.*

enum class RestorePhase { INITIALIZING, IDLE, PICKER_READY, CHOOSING, READING, PREVIEW, CONFIRM, RESTORING, SUCCESS, FAILED }
data class RestoreUiState(val phase: RestorePhase = RestorePhase.INITIALIZING,
    val requestId: String? = null, val preview: RestorePreview? = null, val message: String? = null,
    val interrupted: Boolean = false) {
    val busy get() = phase !in setOf(RestorePhase.IDLE, RestorePhase.SUCCESS, RestorePhase.FAILED)
}

class RestoreViewModel(private val repository: BackupRestoreRepository, private val importer: BackupImporter,
    private val journal: RestoreJournal, private val operations: LearningDataCoordinator,
    private val saved: SavedStateHandle, private val beforeRestore: suspend () -> Unit = {},
    private val afterRestore: () -> Unit = {}, private val snapshotDispatcher: CoroutineDispatcher = Dispatchers.Default) : ViewModel() {
    private val mutableState = MutableStateFlow(RestoreUiState())
    val state = mutableState.asStateFlow()
    private val operationOwner = "restore-${UUID.randomUUID()}"
    private var prepared: PreparedRestore? = null
    private var reading: Job? = null
    private var initialized = false

    init { initialize() }
    private fun initialize() {
        if (!operations.claim(operationOwner)) {
            mutableState.value = RestoreUiState(RestorePhase.FAILED, message = "请等待当前备份操作完成后重试。")
            return
        }
        mutableState.value = RestoreUiState()
        viewModelScope.launch(start = CoroutineStart.UNDISPATCHED) {
            try {
                val record = journal.read()
                val message = if (record != null) {
                    val current = repository.current()
                    when (if (record.fingerprintVersion == 1) current.legacyFingerprint ?: "" else current.fingerprint) {
                        record.after -> "上次操作后，学习数据已与备份完整一致。"
                        record.before -> if (record.after == null) "上次读取备份已中断，原学习数据完整保留。请重新选择备份。"
                            else "上次恢复未提交，原学习数据完整保留。请重新选择备份。"
                        else -> "上次恢复已中断，当前数据与操作记录不同。请检查学习记录后重新选择备份。"
                    }.also { journal.clear() }
                } else if (saved.get<Boolean>("restorePending") == true) "上次选择或读取备份已中断，请重新选择。" else null
                importer.initialize()
                initialized = true
                saved["restorePending"] = false
                mutableState.value = RestoreUiState(RestorePhase.IDLE, message = message, interrupted = message != null)
            } catch (error: Exception) {
                if (error is CancellationException) throw error
                mutableState.value = RestoreUiState(RestorePhase.FAILED, message = "无法核验上次恢复或清理临时文件，请重试。")
            } finally { operations.release(operationOwner) }
        }
    }

    fun start() {
        if (mutableState.value.busy) return
        if (!initialized) { initialize(); return }
        if (!operations.claim(operationOwner)) return
        saved["restorePending"] = true
        mutableState.value = RestoreUiState(RestorePhase.PICKER_READY, requestId = UUID.randomUUID().toString())
    }
    fun acknowledgeInterruption() { mutableState.value = mutableState.value.copy(interrupted = false) }
    fun claimPicker(id: String): Boolean {
        val current = mutableState.value
        if (current.phase != RestorePhase.PICKER_READY || current.requestId != id) return false
        mutableState.value = current.copy(phase = RestorePhase.CHOOSING)
        return true
    }
    fun pickerUnavailable() {
        if (mutableState.value.phase != RestorePhase.CHOOSING) return
        finish(RestoreUiState(RestorePhase.FAILED, message = "无法打开系统文件选择器，请重试。"))
    }
    fun selected(source: String?) {
        if (mutableState.value.phase != RestorePhase.CHOOSING) return
        if (source == null) { finish(RestoreUiState(RestorePhase.IDLE, message = "已取消恢复，学习数据未改变。")); return }
        mutableState.value = RestoreUiState(RestorePhase.READING, message = "正在读取并验证备份…")
        reading = viewModelScope.launch(start = CoroutineStart.UNDISPATCHED) {
            try {
                beforeRestore()
                journal.begin(RestoreOperationRecord(UUID.randomUUID().toString(), repository.current().fingerprint, fingerprintVersion = 2))
                val backup = importer.prepare(source)
                prepared = backup
                val current = repository.current()
                mutableState.value = RestoreUiState(RestorePhase.PREVIEW, preview = RestorePreview(backup.manifest, current))
            } catch (error: Exception) {
                withContext(NonCancellable) { discard(); runCatching { journal.clear() } }
                finish(RestoreUiState(if (error is CancellationException) RestorePhase.IDLE else RestorePhase.FAILED,
                    message = if (error is CancellationException) "已取消读取，学习数据未改变。"
                    else (if (error is BackupImportException) error.message else "备份读取或校验失败，请重试。") + " 学习数据未改变。"))
            }
        }
    }
    fun cancel() {
        if (mutableState.value.phase == RestorePhase.READING) { reading?.cancel(); return }
        if (mutableState.value.phase !in setOf(RestorePhase.PREVIEW, RestorePhase.CONFIRM)) return
        mutableState.value = mutableState.value.copy(phase = RestorePhase.READING)
        viewModelScope.launch(start = CoroutineStart.UNDISPATCHED) {
            val warning = withContext(NonCancellable) {
                discard() + try { journal.clear(); "" } catch (_: Exception) { " 操作标记将在下次启动核验。" }
            }
            finish(RestoreUiState(RestorePhase.IDLE, message = "已取消恢复，学习数据未改变。" + warning))
        }
    }
    fun requestConfirmation() {
        if (mutableState.value.phase == RestorePhase.PREVIEW)
            mutableState.value = mutableState.value.copy(phase = RestorePhase.CONFIRM)
    }
    fun dismissConfirmation() {
        if (mutableState.value.phase == RestorePhase.CONFIRM)
            mutableState.value = mutableState.value.copy(phase = RestorePhase.PREVIEW)
    }
    fun restore() {
        val current = mutableState.value
        val backup = prepared ?: return
        val preview = current.preview ?: return
        if (current.phase != RestorePhase.CONFIRM) return
        mutableState.value = current.copy(phase = RestorePhase.RESTORING, message = "正在完整恢复学习数据，请稍候…")
        viewModelScope.launch(start = CoroutineStart.UNDISPATCHED) {
            // Activity disposal must not turn a committed restore into a cancellation result.
            withContext(NonCancellable) {
                var committed = false
                var result: RestoreUiState
                try {
                    beforeRestore()
                    importer.verify(backup)
                    val target = withContext(snapshotDispatcher) { backup.snapshot.fingerprint() }
                    journal.begin(RestoreOperationRecord(backup.id, preview.local.fingerprint, target, fingerprintVersion = 2))
                    repository.replace(backup.snapshot, preview.local.fingerprint)
                    committed = true
                    afterRestore()
                    result = RestoreUiState(RestorePhase.SUCCESS, message = "学习数据已完整恢复。草稿、历史和批注已更新，外观设置保持不变。")
                } catch (stale: StaleRestorePreview) {
                    try { journal.clear() } catch (_: Exception) { /* checked again on next startup */ }
                    mutableState.value = RestoreUiState(RestorePhase.PREVIEW,
                        preview = preview.copy(local = stale.current), message = "本机数据已变化，请核对最新数量并重新确认。")
                    return@withContext
                } catch (_: Exception) {
                    result = if (committed) RestoreUiState(RestorePhase.SUCCESS, message = "学习数据已完整恢复，请重新打开页面查看。")
                        else RestoreUiState(RestorePhase.FAILED, message = "恢复未提交，原学习数据完整保留。请重新选择备份重试。")
                }
                try { journal.clear() } catch (_: Exception) {
                    result = result.copy(message = result.message + " 操作标记未能清理，下次启动将再次核验结果。")
                }
                val warning = discard()
                finish(result.copy(message = result.message + warning))
            }
        }
    }
    private suspend fun discard(): String {
        val backup = prepared ?: return ""
        prepared = null
        return try { importer.discard(backup); "" } catch (_: Exception) { " 临时文件未能清理，请重新打开应用。" }
    }
    private fun finish(value: RestoreUiState) {
        saved["restorePending"] = false
        operations.release(operationOwner)
        mutableState.value = value
    }
    override fun onCleared() {
        // Active jobs retain their ownership through cancellation cleanup. A
        // replacement Activity must not clear staging or the journal meanwhile.
        if (mutableState.value.phase !in setOf(RestorePhase.INITIALIZING, RestorePhase.READING, RestorePhase.RESTORING)) {
            prepared?.file?.delete()
            operations.release(operationOwner)
        }
        super.onCleared()
    }
    class Factory(private val repository: BackupRestoreRepository, private val importer: BackupImporter,
        private val journal: RestoreJournal, private val operations: LearningDataCoordinator,
        private val before: suspend () -> Unit, private val after: () -> Unit) : ViewModelProvider.Factory {
        @Suppress("UNCHECKED_CAST")
        override fun <T : ViewModel> create(modelClass: Class<T>, extras: CreationExtras): T =
            RestoreViewModel(repository, importer, journal, operations, extras.createSavedStateHandle(), before, after) as T
    }
}
