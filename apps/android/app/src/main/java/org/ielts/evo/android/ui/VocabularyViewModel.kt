package org.ielts.evo.android.ui

import androidx.lifecycle.ViewModel
import androidx.lifecycle.ViewModelProvider
import androidx.lifecycle.viewModelScope
import java.time.Instant
import java.util.UUID
import kotlinx.coroutines.*
import kotlinx.coroutines.flow.*
import org.ielts.evo.android.data.*
import org.ielts.evo.android.domain.*

data class VocabularyEditor(val id: String, val word: String, val meaning: String, val note: String,
    val dictionary: DictionaryEntry?, val context: VocabularyContextSnapshot?, val generation: Long,
    val original: VocabularyEntry? = null) {
    val dirty get() = original?.let { word != it.word || meaning != it.meaning || note != it.note } ?: true
}
data class VocabularyUiState(
    val entries: List<VocabularyEntry> = emptyList(), val loaded: Boolean = false, val listError: String? = null,
    val filter: String = "", val savedTab: Boolean = false, val lookupOpen: Boolean = false,
    val query: String = "", val result: DictionaryLookup? = null, val searching: Boolean = false,
    val resource: DictionaryResourceState = DictionaryResourceState.UNINITIALIZED,
    val context: VocabularyContextSnapshot? = null, val detail: VocabularyEntry? = null,
    val editor: VocabularyEditor? = null, val deleting: VocabularyEntry? = null,
    val busy: Boolean = false, val operation: Boolean = false, val error: String? = null, val notice: String? = null,
    val timingError: String? = null, val discard: Boolean = false, val duplicate: VocabularyEntry? = null, val showDuplicate: Boolean = false,
)

class VocabularyViewModel(private val dictionary: DictionaryRepository, private val repository: VocabularyRepository,
    private val operations: LearningDataCoordinator, studyRepository: VocabularyStudyRepository? = null,
    private val overlayChanged: (Boolean) -> Unit = {}) : ViewModel() {
    private val mutable = MutableStateFlow(VocabularyUiState())
    val state = mutable.asStateFlow()
    private val study = studyRepository?.let { VocabularyStudyTracker(it, operations, viewModelScope) }
    private var foreground = false
    private var focused = false
    private var obscuring = false
    private fun change(transform: (VocabularyUiState) -> VocabularyUiState) { mutable.update(transform); reconcileStudy() }
    private fun reconcileStudy() {
        val s = state.value
        val overlay = s.lookupOpen || s.detail != null || s.editor != null
        if (overlay && !obscuring) { obscuring = true; overlayChanged(true) }
        val detail = s.detail ?: s.editor?.original
        val exact = s.result?.exact?.takeIf { s.lookupOpen && !s.searching && it.senses().isNotEmpty() }
        val target = detail?.let { VocabularyStudyTarget("saved", entryId = it.id) }
            ?: exact?.let { VocabularyStudyTarget("lookup", lookupKey = it.key) }
        study?.select(target, foreground && focused && !s.busy && operations.operation.value == null &&
            s.editor == null && s.deleting == null && !s.discard && !s.showDuplicate)
        // Stop the vocabulary clock before allowing the underlying practice to resume.
        if (!overlay && obscuring) { obscuring = false; overlayChanged(false) }
    }
    fun foreground(value: Boolean) { foreground = value; reconcileStudy() }
    fun focused(value: Boolean) { focused = value; reconcileStudy() }
    fun retryTiming() { viewModelScope.launch { study?.flush() } }
    suspend fun prepareDataOperation() { study?.pauseAndFlush() }
    suspend fun clearLookupTiming() { requireNotNull(study).clearLookup() }
    private var queryJob: Job? = null
    private var listJob: Job? = null
    init {
        reload()
        study?.let { tracker -> viewModelScope.launch { tracker.error.collect { value -> mutable.update { it.copy(timingError = value) } } } }
        viewModelScope.launch { dictionary.state.collect { value -> change { it.copy(resource = value) } } }
        viewModelScope.launch { operations.operation.collect { value -> change { it.copy(operation = value != null) } } }
        viewModelScope.launch { operations.generation.drop(1).collect { restored() } }
    }
    private fun writable() = !state.value.busy && operations.operation.value == null
    fun reload() {
        listJob?.cancel()
        listJob = viewModelScope.launch {
            try { repository.entries.collect { rows -> change { it.copy(entries = rows, loaded = true, listError = null) } } }
            catch (error: Exception) { if (error is CancellationException) throw error
                change { it.copy(listError = "词汇本暂时无法读取，请重试。") } }
        }
    }
    fun tab(saved: Boolean) { change { it.copy(savedTab = saved) } }
    fun filter(value: String) { change { it.copy(filter = value) } }
    fun lookup(context: VocabularyContextSnapshot? = null) {
        if (!writable()) return
        change { it.copy(lookupOpen = true, context = context, detail = null, editor = null, error = null, notice = null) }
        query(context?.quote.orEmpty())
    }
    fun select(asset: ReadingAsset, block: Int, start: Int, end: Int) {
        runCatching { VocabularyContextSnapshot.capture(asset, block, start, end) }.onSuccess(::lookup)
    }
    fun query(value: String) {
        if (state.value.busy) return
        queryJob?.cancel()
        change { it.copy(query = value, result = null, searching = true, error = null) }
        queryJob = viewModelScope.launch {
            delay(200)
            val result = dictionary.lookup(value)
            ensureActive()
            change { it.copy(result = result, searching = false) }
        }
    }
    fun retryDictionary() { query(state.value.query) }
    fun collect(entry: DictionaryEntry?, meaning: String = "") {
        if (!writable()) return
        change { it.copy(editor = VocabularyEditor(UUID.randomUUID().toString(), entry?.word ?: it.query.trim(),
            meaning, "", entry, it.context, operations.generation.value), error = null, duplicate = null) }
    }
    fun detail(entry: VocabularyEntry) {
        if (!writable()) return
        change { it.copy(detail = entry, editor = null, lookupOpen = false, error = null, notice = null) }
    }
    fun edit() {
        if (!writable()) return
        val original = state.value.detail ?: return
        change { it.copy(editor = VocabularyEditor(original.id, original.word, original.meaning, original.note,
            original.dictionary, null, operations.generation.value, original), detail = null, error = null, duplicate = null) }
    }
    fun word(value: String) { if (writable()) change { it.copy(editor = it.editor?.copy(word = value), duplicate = null, error = null) } }
    fun meaning(value: String) { if (writable()) change { it.copy(editor = it.editor?.copy(meaning = value), duplicate = null, error = null) } }
    fun note(value: String) { if (writable()) change { it.copy(editor = it.editor?.copy(note = value), error = null) } }
    fun save() {
        if (!writable()) return
        val editor = state.value.editor ?: return
        if (VocabularyText.word(editor.word).isBlank() || VocabularyText.meaning(editor.meaning).isBlank()) {
            change { it.copy(error = "请填写词面与收藏释义。") }; return
        }
        change { it.copy(busy = true, error = null, duplicate = null) }
        viewModelScope.launch {
            try {
                val saved = if (editor.original != null) repository.update(editor.original, editor.word, editor.meaning, editor.note, editor.generation)
                else Instant.now().toString().let { time -> repository.collect(VocabularyEntry(editor.id, editor.word,
                    editor.meaning, editor.note, editor.dictionary, listOfNotNull(editor.context), time, time), editor.generation) }
                if (editor.generation == operations.generation.value) change {
                    it.copy(editor = null, detail = saved, lookupOpen = false, notice = "已保存到词汇本", busy = false) }
            } catch (error: Exception) {
                if (error is CancellationException) throw error
                if (editor.generation == operations.generation.value) change { it.copy(busy = false,
                    duplicate = (error as? DuplicateVocabulary)?.existing,
                    error = if (error is DuplicateVocabulary) "已有相同词面与释义。当前输入已保留，可查看已有记录或继续修改。" else "保存失败，输入已保留。请重试；记录若已变更，请重新打开。") }
            }
        }
    }
    fun showDuplicate(value: Boolean) { change { it.copy(showDuplicate = value) } }
    fun requestDelete() { if (writable()) change { it.copy(deleting = it.detail, error = null) } }
    fun cancelDelete() { if (!state.value.busy) change { it.copy(deleting = null, error = null) } }
    fun delete() {
        if (!writable()) return
        val original = state.value.deleting ?: return
        val generation = operations.generation.value
        change { it.copy(busy = true, error = null) }
        viewModelScope.launch {
            try {
                if (study != null) study.deleteEntry(original.id) { repository.delete(original, generation) }
                else repository.delete(original, generation)
                if (generation == operations.generation.value) change { it.copy(busy = false, deleting = null, detail = null, notice = "已删除词汇") }
            } catch (error: Exception) {
                if (error is CancellationException) throw error
                if (generation == operations.generation.value) change { it.copy(busy = false, error = "删除失败，请重试；记录若已变更，请重新打开。") }
            }
        }
    }
    fun close() {
        if (state.value.busy) return
        if (state.value.editor?.dirty == true) change { it.copy(discard = true) } else discard()
    }
    fun keepEditing() { change { it.copy(discard = false) } }
    fun discard() {
        queryJob?.cancel()
        change { it.copy(editor = null, detail = null, lookupOpen = false, deleting = null,
            discard = false, error = null, duplicate = null, showDuplicate = false, searching = false) }
    }
    fun restored() {
        study?.restored()
        discard()
        change { it.copy(busy = false, notice = "学习数据已恢复，请重新打开词汇。") }
        reload()
    }
    class Factory(private val dictionary: DictionaryRepository, private val repository: VocabularyRepository,
        private val operations: LearningDataCoordinator, private val studyRepository: VocabularyStudyRepository? = null,
        private val overlayChanged: (Boolean) -> Unit = {}) : ViewModelProvider.Factory {
        @Suppress("UNCHECKED_CAST") override fun <T : ViewModel> create(modelClass: Class<T>): T = VocabularyViewModel(dictionary, repository, operations, studyRepository, overlayChanged) as T
    }
}
