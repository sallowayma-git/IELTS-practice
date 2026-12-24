package org.ielts.evo.android.ui

import androidx.lifecycle.ViewModel
import androidx.lifecycle.ViewModelProvider
import androidx.lifecycle.viewModelScope
import java.util.UUID
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Job
import kotlinx.coroutines.cancelChildren
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.catch
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import org.ielts.evo.android.data.AnnotationRepository
import org.ielts.evo.android.domain.*

data class AnnotationEditor(val id: String, val anchor: AnnotationAnchor, val note: String, val original: PassageAnnotation? = null) {
    val dirty get() = original == null || note != original.note
}
data class AnnotationJump(val versionId: String, val anchor: AnnotationAnchor, val serial: Long)
data class AnnotationUiState(
    val rootAsset: ReadingAsset? = null,
    val asset: ReadingAsset? = null,
    val versionId: String = "",
    val annotations: List<PassageAnnotation> = emptyList(),
    val versions: List<AnnotationVersion> = emptyList(),
    val loaded: Boolean = false,
    val panelOpen: Boolean = false,
    val showArchivedPassage: Boolean = false,
    val editor: AnnotationEditor? = null,
    val deleting: PassageAnnotation? = null,
    val confirmDiscard: Boolean = false,
    val busy: Boolean = false,
    val error: String? = null,
    val notice: String? = null,
    val jump: AnnotationJump? = null,
)

class AnnotationViewModel(private val repository: AnnotationRepository) : ViewModel() {
    private val mutableState = MutableStateFlow(AnnotationUiState())
    val state = mutableState.asStateFlow()
    private var notesJob: Job? = null
    private var versionsJob: Job? = null
    private var jumpSerial = 0L

    fun restored() {
        viewModelScope.coroutineContext.cancelChildren()
        notesJob?.cancel(); versionsJob?.cancel()
        mutableState.value = AnnotationUiState()
        jumpSerial = 0
    }

    fun bind(asset: ReadingAsset?) {
        val old = mutableState.value.rootAsset
        if (old == asset) return
        notesJob?.cancel(); versionsJob?.cancel()
        mutableState.value = AnnotationUiState(rootAsset = asset)
        if (asset != null) {
            watchVersions(asset)
            watchAnnotations(asset)
        }
    }

    private fun watchVersions(asset: ReadingAsset) {
        versionsJob?.cancel()
        versionsJob = viewModelScope.launch {
            repository.versions(asset.id).catch { error ->
                if (error is CancellationException) throw error
                mutableState.update { it.copy(error = "批注版本读取失败，请重试。") }
            }.collect { versions -> mutableState.update { it.copy(versions = versions) } }
        }
    }

    private fun watchAnnotations(asset: ReadingAsset) {
        notesJob?.cancel()
        val versionId = AnnotationContent.versionId(asset)
        mutableState.update { it.copy(asset = asset, versionId = versionId, annotations = emptyList(), loaded = false, error = null) }
        notesJob = viewModelScope.launch {
            repository.annotations(versionId).catch { error ->
                if (error is CancellationException) throw error
                mutableState.update { it.copy(error = "批注读取失败，请重试。") }
            }.collect { notes ->
                mutableState.update { current ->
                    if (current.versionId == versionId) current.copy(annotations = notes, loaded = true) else current
                }
            }
        }
    }

    fun retryLoad() {
        val current = mutableState.value
        if (current.busy) return
        current.rootAsset?.let(::watchVersions)
        current.asset?.let(::watchAnnotations)
    }

    fun openPanel() { mutableState.update { it.copy(panelOpen = true, notice = null) } }
    fun showList() { mutableState.update { it.copy(panelOpen = true, showArchivedPassage = false) } }

    fun chooseVersion(id: String) = viewModelScope.launch {
        val current = mutableState.value
        val root = current.rootAsset ?: return@launch
        if (current.busy || current.editor != null) return@launch
        mutableState.update { it.copy(busy = true, error = null) }
        try {
            val asset = if (id == AnnotationContent.versionId(root)) root else repository.versionAsset(id)
            require(asset.id == root.id)
            watchAnnotations(asset)
            mutableState.update { it.copy(busy = false, showArchivedPassage = id != AnnotationContent.versionId(root)) }
        } catch (error: Exception) {
            if (error is CancellationException) throw error
            mutableState.update { it.copy(busy = false, error = "无法打开此版本，批注仍保留。请重试。") }
        }
    }

    fun select(asset: ReadingAsset, block: Int, start: Int, end: Int) {
        val current = mutableState.value
        if (current.busy || !current.loaded || current.versionId != AnnotationContent.versionId(asset)) return
        val anchor = runCatching { AnnotationContent.anchor(asset, block, minOf(start, end), maxOf(start, end)) }.getOrNull() ?: return
        val existing = current.annotations.singleOrNull { it.anchor == anchor }
        mutableState.update { it.copy(editor = AnnotationEditor(existing?.id ?: UUID.randomUUID().toString(), anchor, existing?.note.orEmpty(), existing), error = null, notice = null) }
    }

    fun edit(annotation: PassageAnnotation) {
        if (mutableState.value.busy) return
        mutableState.update { it.copy(editor = AnnotationEditor(annotation.id, annotation.anchor, annotation.note, annotation), error = null, notice = null) }
    }
    fun note(value: String) {
        if (!mutableState.value.busy) mutableState.update { it.copy(editor = it.editor?.copy(note = value)) }
    }

    fun save() = viewModelScope.launch {
        val current = mutableState.value
        val editor = current.editor ?: return@launch
        val asset = current.asset ?: return@launch
        if (current.busy) return@launch
        mutableState.update { it.copy(busy = true, error = null) }
        try {
            val saved = editor.original?.let { repository.update(it, editor.note) }
                ?: repository.create(asset, editor.anchor, editor.note, editor.id)
            if (saved.id != editor.id && saved.note != editor.note) {
                mutableState.update { it.copy(busy = false, editor = editor.copy(id = saved.id, original = saved),
                    error = "此选区已有批注。请核对笔记后再次保存。") }
            } else mutableState.update { it.copy(busy = false, editor = null, notice = "批注已保存") }
        } catch (error: Exception) {
            if (error is CancellationException) throw error
            mutableState.update { it.copy(busy = false, error = "批注保存失败，输入已保留。请重试；若记录已变更，请重新打开。") }
        }
    }

    fun requestDelete(annotation: PassageAnnotation) {
        if (!mutableState.value.busy) mutableState.update { it.copy(deleting = annotation, error = null) }
    }
    fun cancelDelete() { if (!mutableState.value.busy) mutableState.update { it.copy(deleting = null, error = null) } }
    fun delete() = viewModelScope.launch {
        val current = mutableState.value
        val annotation = current.deleting ?: return@launch
        if (current.busy) return@launch
        mutableState.update { it.copy(busy = true, error = null) }
        try {
            repository.delete(annotation)
            mutableState.update { it.copy(deleting = null, editor = null, busy = false, notice = "批注已删除") }
        } catch (error: Exception) {
            if (error is CancellationException) throw error
            mutableState.update { it.copy(busy = false, error = "删除失败，批注仍保留。请重试；若记录已变更，请重新打开。") }
        }
    }

    fun requestClose() {
        val current = mutableState.value
        if (current.busy) return
        if (current.editor?.dirty == true) mutableState.update { it.copy(confirmDiscard = true) }
        else closeEditorOrPanel()
    }
    fun keepEditing() { mutableState.update { it.copy(confirmDiscard = false) } }
    fun discard() { closeEditorOrPanel() }
    private fun closeEditorOrPanel() {
        val current = mutableState.value
        if (current.editor != null) mutableState.update { it.copy(editor = null, confirmDiscard = false, error = null) }
        else {
            mutableState.update { it.copy(panelOpen = false, showArchivedPassage = false, error = null) }
            current.rootAsset?.let { root -> if (AnnotationContent.versionId(root) != current.versionId) watchAnnotations(root) }
        }
    }

    fun locate(annotation: PassageAnnotation) {
        val current = mutableState.value
        if (current.busy) return
        val archived = current.rootAsset?.let { AnnotationContent.versionId(it) != annotation.versionId } == true
        mutableState.update { it.copy(panelOpen = archived, showArchivedPassage = archived,
            jump = AnnotationJump(annotation.versionId, annotation.anchor, ++jumpSerial)) }
    }
    fun consumeJump(serial: Long) { mutableState.update { if (it.jump?.serial == serial) it.copy(jump = null) else it } }

    class Factory(private val repository: AnnotationRepository) : ViewModelProvider.Factory {
        @Suppress("UNCHECKED_CAST")
        override fun <T : ViewModel> create(modelClass: Class<T>): T = AnnotationViewModel(repository) as T
    }
}
