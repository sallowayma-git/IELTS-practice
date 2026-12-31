package org.ielts.evo.android.ui

import androidx.lifecycle.SavedStateHandle
import androidx.lifecycle.ViewModel
import androidx.lifecycle.ViewModelProvider
import androidx.lifecycle.createSavedStateHandle
import androidx.lifecycle.viewModelScope
import androidx.lifecycle.viewmodel.CreationExtras
import java.util.UUID
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineStart
import kotlinx.coroutines.NonCancellable
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.ielts.evo.android.data.*

enum class BackupPhase { IDLE, PREPARING, PICKER_READY, CHOOSING, WRITING, SUCCESS, FAILED }

data class BackupUiState(val phase: BackupPhase = BackupPhase.IDLE, val fileName: String = "",
    val requestId: String? = null, val message: String? = null, val interrupted: Boolean = false) {
    val busy: Boolean get() = phase in setOf(BackupPhase.PREPARING, BackupPhase.PICKER_READY, BackupPhase.CHOOSING, BackupPhase.WRITING)
}

class BackupViewModel(private val repository: BackupRepository, private val exporter: BackupExporter,
    private val savedState: SavedStateHandle, private val operations: LearningDataCoordinator = LearningDataCoordinator(),
    private val prepareData: suspend () -> Unit = {}) : ViewModel() {
    private val interrupted = savedState.get<Boolean>("backupPending") == true
    private val mutableState = MutableStateFlow(if (interrupted) BackupUiState(phase = BackupPhase.FAILED,
        message = "上次导出已中断，请重新导出。若保存位置留下文件，请删除该不完整文件。", interrupted = true) else BackupUiState())
    val state = mutableState.asStateFlow()
    private val operationOwner = "export-${UUID.randomUUID()}"
    private var prepared: PreparedBackup? = null
    private val initialization = viewModelScope.launch(start = CoroutineStart.UNDISPATCHED) {
        // A previous Activity may still be finishing a cancelled operation.
        // That owner cleans its own files; do not remove an active archive.
        if (operations.operation.value == null) {
            try { exporter.initialize() }
            catch (error: Exception) {
                if (error is CancellationException) throw error
                if (!mutableState.value.busy) mutableState.value = BackupUiState(BackupPhase.FAILED, message = "临时备份清理失败，请重试。")
            }
        }
    }

    init {
        savedState["backupPending"] = false
    }

    fun start() {
        if (mutableState.value.busy) return
        if (!operations.claim(operationOwner)) return
        savedState["backupPending"] = true
        mutableState.value = BackupUiState(BackupPhase.PREPARING, message = "正在准备学习数据备份…")
        viewModelScope.launch(start = CoroutineStart.UNDISPATCHED) {
            try {
                initialization.join()
                prepareData()
                val backup = exporter.prepare(repository.capture())
                prepared = backup
                mutableState.value = BackupUiState(BackupPhase.PICKER_READY, backup.displayName, backup.id, "请选择备份保存位置。")
            } catch (error: Exception) {
                savedState["backupPending"] = false
                operations.release(operationOwner)
                if (error is CancellationException) throw error
                mutableState.value = BackupUiState(BackupPhase.FAILED, message = "备份无法准备，请重试。已保存的学习数据未改变。")
            }
        }
    }

    fun claimPicker(requestId: String): Boolean {
        val current = mutableState.value
        if (current.phase != BackupPhase.PICKER_READY || current.requestId != requestId) return false
        mutableState.value = current.copy(phase = BackupPhase.CHOOSING)
        return true
    }

    fun pickerUnavailable() = finishSelection(null, unavailable = true)
    fun selected(destination: String?) = finishSelection(destination, unavailable = false)
    fun acknowledgeInterruption() { mutableState.value = mutableState.value.copy(interrupted = false) }

    private fun finishSelection(destination: String?, unavailable: Boolean) {
        if (mutableState.value.phase != BackupPhase.CHOOSING) return
        val backup = prepared ?: return
        mutableState.value = mutableState.value.copy(phase = BackupPhase.WRITING, requestId = null, message = "正在保存并验证备份…")
        viewModelScope.launch(start = CoroutineStart.UNDISPATCHED) {
            var result = BackupUiState(message = "已取消导出。")
            try {
                if (unavailable) result = BackupUiState(BackupPhase.FAILED, message = "无法打开系统文件选择器，请重试。")
                else if (destination != null) {
                    exporter.save(backup, destination)
                    val counts = backup.manifest.counts
                    result = BackupUiState(BackupPhase.SUCCESS, backup.displayName,
                        message = "备份已保存并验证：${counts.drafts} 份草稿、${counts.attempts} 条历史、${counts.annotations} 条批注、${counts.annotationVersions} 个文章版本。" +
                            "${counts.setDrafts} 份套题草稿、${counts.setAttempts} 条套题历史、${counts.mistakeSources} 份错题来源、${counts.mistakes} 条错题、${counts.reviewDrafts} 份重练草稿、${counts.reviewAttempts} 次重练结果、${counts.vocabulary} 条词汇、${counts.dictationDrafts} 份听写草稿、${counts.dictationAttempts} 轮听写、${counts.vocabularyStudy} 条词汇浏览计时。")
                }
            } catch (error: Exception) {
                if (error is CancellationException) throw error
                result = BackupUiState(BackupPhase.FAILED, backup.displayName,
                    message = "导出未完成，学习数据未改变。请重试；若保存位置留下文件，请删除该不完整文件。")
            } finally {
                withContext(NonCancellable) {
                    try { exporter.discard(backup) }
                    catch (_: Exception) {
                        result = result.copy(message = (result.message ?: "导出已中断。") + " 临时文件未能清理，请重新打开应用后重试。")
                    }
                }
                prepared = null
                savedState["backupPending"] = false
                operations.release(operationOwner)
            }
            mutableState.value = result
        }
    }

    override fun onCleared() {
        // A picker can outlive a finished Activity. Never retain its private archive.
        if (mutableState.value.phase !in setOf(BackupPhase.PREPARING, BackupPhase.WRITING)) {
            prepared?.file?.delete()
            operations.release(operationOwner)
        }
        super.onCleared()
    }

    class Factory(private val repository: BackupRepository, private val exporter: BackupExporter,
        private val operations: LearningDataCoordinator = LearningDataCoordinator(),
        private val prepareData: suspend () -> Unit = {}) : ViewModelProvider.Factory {
        @Suppress("UNCHECKED_CAST")
        override fun <T : ViewModel> create(modelClass: Class<T>, extras: CreationExtras): T =
            BackupViewModel(repository, exporter, extras.createSavedStateHandle(), operations, prepareData) as T
    }
}
