package org.ielts.evo.android.ui

import android.os.SystemClock
import androidx.lifecycle.*
import java.util.UUID
import kotlinx.coroutines.*
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.flow.*
import org.ielts.evo.android.data.*
import org.ielts.evo.android.domain.*

enum class DictationScreen { HOME, CREATE, PRACTICE, RESULT }
data class DictationDeletion(val draft: DictationDraft? = null, val attempt: DictationAttempt? = null)
data class DictationUiState(val tab: Boolean = false, val screen: DictationScreen = DictationScreen.HOME,
    val entries: List<VocabularyEntry> = emptyList(), val drafts: List<DictationDraft> = emptyList(),
    val attempts: List<DictationAttempt> = emptyList(), val selected: Map<String, VocabularyEntry> = emptyMap(),
    val query: String = "", val count: Int? = null, val catalog: PronunciationCatalog? = null, val voice: DictationVoice? = null,
    val draft: DictationDraft? = null, val result: DictationAttempt? = null, val pending: String? = null,
    val busy: Boolean = false, val operation: Boolean = false, val savedRevision: Long = -1,
    val elapsedMs: Long = 0, val saveError: String? = null, val error: String? = null,
    val deleting: DictationDeletion? = null, val notice: String? = null) {
    val filtered get() = entries.filter { VocabularyText.word(query) in VocabularyText.word("${it.word}\n${it.meaning}\n${it.note}") }
}

class DictationViewModel(private val repository: DictationRepository, private val vocabulary: VocabularyRepository,
    private val pronunciation: OfflinePronunciation, private val operations: LearningDataCoordinator,
    private val nowMs: () -> Long = SystemClock::elapsedRealtime) : ViewModel() {
    private val mutable = MutableStateFlow(DictationUiState())
    val state = mutable.asStateFlow()
    private var clock = PracticeClock()
    private var foreground = false
    private var obscured = false
    private var visible = false
    private var epoch = 0L
    private data class Save(val draft: DictationDraft, val generation: Long, val epoch: Long,
        val done: CompletableDeferred<Boolean>? = null)
    private val saves = Channel<Save>(Channel.UNLIMITED)
    init {
        viewModelScope.launch { vocabulary.entries.catch { listFailure() }.collect { rows -> mutable.update { it.copy(entries = rows) } } }
        viewModelScope.launch { repository.drafts.catch { listFailure() }.collect { rows -> mutable.update { it.copy(drafts = rows) } } }
        viewModelScope.launch { repository.attempts.catch { listFailure() }.collect { rows -> mutable.update { it.copy(attempts = rows) } } }
        viewModelScope.launch { operations.operation.collect { value -> mutable.update { it.copy(operation = value != null) }; reconcileClock() } }
        viewModelScope.launch { operations.generation.drop(1).collect { restored() } }
        viewModelScope.launch { pronunciation.events.collect(::event) }
        viewModelScope.launch {
            for (save in saves) {
                try {
                    check(save.generation == operations.generation.value && save.epoch == epoch)
                    repository.save(save.draft, save.generation)
                    mutable.update { if (matches(save)) it.copy(savedRevision = maxOf(it.savedRevision, save.draft.revision), saveError = null) else it }
                    save.done?.complete(true)
                } catch (error: Exception) {
                    if (error is CancellationException) { save.done?.cancel(); throw error }
                    mutable.update { if (matches(save)) it.copy(saveError = "保存失败，输入已保留。请重试后再离开。") else it }
                    save.done?.complete(false)
                }
            }
        }
        viewModelScope.launch {
            var ticks = 0
            while (true) {
                delay(1000)
                if (state.value.draft != null) {
                    mutable.update { it.copy(elapsedMs = clock.elapsed(nowMs())) }
                    if (++ticks % 5 == 0 && active()) edit { it.revise() }
                }
            }
        }
    }
    private fun listFailure() { mutable.update { it.copy(error = "听写记录暂时无法读取，请重新打开应用后重试。") } }
    private fun matches(save: Save) = state.value.draft?.id == save.draft.id && save.generation == operations.generation.value && save.epoch == epoch
    private fun writable() = !state.value.busy && operations.operation.value == null
    private fun active() = !obscured && foreground && visible && state.value.tab && state.value.draft?.let { !it.paused && !it.feedback } == true && writable()
    private fun reconcileClock() { clock.setActive(active(), nowMs()) }
    private fun stopPlayback() { mutable.update { it.copy(pending = null) }; pronunciation.stop() }
    fun obscured(value: Boolean) { obscured = value; if (value) stopPlayback(); reconcileClock() }
    fun foreground(value: Boolean) {
        foreground = value; pronunciation.foreground(value); if (!value) stopPlayback()
        reconcileClock(); if (!value) edit { it.revise() }
    }
    fun visible(value: Boolean) {
        visible = value; if (!value) stopPlayback(); reconcileClock(); if (!value) edit { it.revise() }
    }
    private fun edit(transform: (DictationDraft) -> DictationDraft) {
        if (!writable()) return
        val draft = state.value.draft ?: return
        val changed = transform(draft).copy(durationMs = clock.elapsed(nowMs()))
        mutable.update { it.copy(draft = changed, elapsedMs = changed.durationMs) }
        saves.trySend(Save(changed, operations.generation.value, epoch))
    }
    fun input(value: String) { if (state.value.draft?.let { !it.feedback && !it.paused } == true) edit { it.input(value) } }
    fun retrySave() = edit { it.revise() }
    fun pause() {
        if (!writable() || state.value.draft?.feedback != false) return
        stopPlayback(); clock.setActive(false, nowMs())
        edit { it.copy(paused = !it.paused).revise() }; reconcileClock()
    }
    private suspend fun flush(): Boolean {
        val draft = state.value.draft ?: return true
        val changed = draft.copy(durationMs = clock.elapsed(nowMs())).revise()
        mutable.update { it.copy(draft = changed, elapsedMs = changed.durationMs) }
        val result = CompletableDeferred<Boolean>()
        saves.send(Save(changed, operations.generation.value, epoch, result))
        return result.await()
    }
    private fun action(block: suspend (Long, Long) -> Unit) = viewModelScope.launch {
        if (!writable()) return@launch
        val generation = operations.generation.value; val session = epoch
        mutable.update { it.copy(busy = true, error = null) }; reconcileClock()
        try { block(generation, session) }
        catch (error: Exception) {
            if (error is CancellationException && error !is TimeoutCancellationException) throw error
            if (current(generation, session)) mutable.update { it.copy(error = when (error) {
                is ChangedDictationSelection -> "收藏已变更，选择已刷新。请核对后重新开始。"
                is TimeoutCancellationException -> "语音引擎响应超时，请检查系统语音设置后重新检测。"
                else -> "操作未完成，当前输入已保留。请重试；语音不可用时请重新检测并选择。"
            }, selected = if (error is ChangedDictationSelection) it.entries.filter { entry -> entry.id in it.selected }.associateBy { entry -> entry.id } else it.selected) }
        } finally {
            if (current(generation, session)) mutable.update { it.copy(busy = false) }
            reconcileClock()
        }
    }
    private fun current(generation: Long, session: Long) = generation == operations.generation.value && session == epoch
    fun tab(value: Boolean, onChanged: () -> Unit = {}) = action { generation, session ->
        stopPlayback(); if (!flush() || !current(generation, session)) return@action
        mutable.update { it.copy(tab = value, screen = DictationScreen.HOME, draft = null, result = null, deleting = null) }
        onChanged()
    }
    fun newRound() = action { generation, session ->
        stopPlayback(); if (!flush() || !current(generation, session)) return@action
        mutable.update { it.copy(screen = DictationScreen.CREATE, draft = null, result = null, selected = emptyMap(), query = "", count = null) }
        val catalog = pronunciation.discover()
        if (current(generation, session)) mutable.update { it.copy(catalog = catalog, voice = catalog.preferred) }
    }
    fun query(value: String) { if (writable()) mutable.update { it.copy(query = value) } }
    fun mode(count: Int?) { require(count == null || count in setOf(10, 20)); if (writable()) mutable.update { it.copy(count = count) } }
    fun toggle(entry: VocabularyEntry) { if (writable()) mutable.update {
        it.copy(selected = if (entry.id in it.selected) it.selected - entry.id else it.selected + (entry.id to entry))
    } }
    fun selectFiltered() { if (writable()) mutable.update { it.copy(selected = it.selected + it.filtered.associateBy { entry -> entry.id }) } }
    fun clearSelection() { if (writable()) mutable.update { it.copy(selected = emptyMap()) } }
    fun voice(value: DictationVoice) = action { generation, session ->
        stopPlayback()
        val actual = pronunciation.select(value)
        if (!current(generation, session)) return@action
        mutable.update { it.copy(voice = actual) }
        state.value.draft?.let { draft ->
            val changed = draft.copy(voice = actual).revise()
            mutable.update { it.copy(draft = changed) }
            check(flush())
        }
    }
    fun detect() = action { generation, session ->
        stopPlayback()
        val catalog = pronunciation.discover()
        if (current(generation, session)) mutable.update {
            val previous = it.draft?.voice ?: it.voice
            val matching = catalog.voices.firstOrNull { candidate -> candidate.engine == previous?.engine && candidate.name == previous.name && candidate.locale == previous.locale }
            it.copy(catalog = catalog, voice = matching ?: if (it.draft == null) catalog.preferred else null,
                notice = if (matching == null && it.draft != null) "本轮原语音不可用，请明确选择新的英语离线语音。" else null)
        }
    }
    fun start() = action { generation, session ->
        val before = state.value
        val selected = if (before.count == null) before.selected.values.toList() else before.entries
        check(selected.isNotEmpty())
        val voice = pronunciation.select(requireNotNull(before.voice))
        if (!current(generation, session)) return@action
        val draft = repository.create(selected, voice, before.count, generation)
        if (current(generation, session)) opened(draft)
    }
    private fun opened(draft: DictationDraft) {
        clock = PracticeClock(draft.durationMs)
        mutable.update { it.copy(screen = DictationScreen.PRACTICE, draft = draft, result = null, voice = draft.voice,
            savedRevision = draft.revision, elapsedMs = draft.durationMs, pending = null, error = null, saveError = null, notice = null) }
    }
    fun open(id: String) = action { generation, session ->
        stopPlayback(); if (!flush() || !current(generation, session)) return@action
        val draft = repository.load(id)
        if (current(generation, session)) opened(draft)
    }
    fun play() = action { generation, session ->
        val draft = state.value.draft ?: return@action
        if (!foreground || !visible || draft.feedback || draft.paused) return@action
        stopPlayback()
        val request = "$generation:$session:${draft.id}:${draft.index}:${UUID.randomUUID()}"
        mutable.update { it.copy(pending = request) }
        try {
            pronunciation.select(draft.voice)
            if (current(generation, session) && state.value.pending == request && foreground && visible) pronunciation.play(request, draft.items[draft.index].word)
        } catch (error: Throwable) { if (state.value.pending == request) stopPlayback(); throw error }
    }
    private fun event(event: PronunciationEvent) {
        val before = state.value
        if (before.pending != event.request || before.draft == null || before.draft.feedback || !foreground || !visible || !before.tab) return
        when (event) {
            is PronunciationEvent.Started -> Unit
            is PronunciationEvent.Failed -> mutable.update { it.copy(pending = null, error = event.reason) }
            is PronunciationEvent.Completed -> {
                mutable.update { it.copy(pending = null) }
                // Completion may arrive before play() returns. It must still be persisted.
                val changed = before.draft.heard(event.voice).copy(durationMs = clock.elapsed(nowMs()))
                mutable.update { it.copy(draft = changed) }
                saves.trySend(Save(changed, operations.generation.value, epoch))
            }
        }
    }
    fun submit(unknown: Boolean) = action { generation, session ->
        val draft = state.value.draft ?: return@action
        if (draft.feedback || draft.paused || draft.current.plays == 0) return@action
        stopPlayback(); if (!flush() || !current(generation, session)) return@action
        val submission = repository.submit(requireNotNull(state.value.draft), unknown, generation)
        if (current(generation, session)) {
            if (submission.attempt != null) mutable.update { it.copy(screen = DictationScreen.RESULT, result = submission.attempt, draft = null) }
            else submission.draft?.let { feedback -> mutable.update { it.copy(draft = feedback, savedRevision = feedback.revision, saveError = null) } }
        }
    }
    fun next() = action { generation, session ->
        stopPlayback(); if (!flush() || !current(generation, session)) return@action
        val next = requireNotNull(state.value.draft).next()
        repository.save(next, generation)
        if (current(generation, session)) mutable.update { it.copy(draft = next, savedRevision = next.revision, saveError = null) }
    }
    fun showResult(value: DictationAttempt) = action { generation, session ->
        stopPlayback(); if (!flush() || !current(generation, session)) return@action
        mutable.update { it.copy(screen = DictationScreen.RESULT, result = value, draft = null) }
    }
    fun requestDelete(value: DictationDeletion) { if (writable()) mutable.update { it.copy(deleting = value) } }
    fun cancelDelete() { if (writable()) mutable.update { it.copy(deleting = null) } }
    fun delete() = action { generation, session ->
        val deletion = state.value.deleting ?: return@action
        deletion.draft?.let { repository.deleteDraft(it, generation) }
        deletion.attempt?.let { repository.deleteAttempt(it.id, generation) }
        if (current(generation, session)) mutable.update { it.copy(deleting = null, notice = "本轮已删除") }
    }
    fun back(onLeft: () -> Unit = {}) = action { generation, session ->
        stopPlayback(); if (!flush() || !current(generation, session)) return@action
        val home = state.value.screen == DictationScreen.HOME
        mutable.update { it.copy(screen = DictationScreen.HOME, draft = null, result = null, deleting = null) }
        if (home) onLeft()
    }
    fun leave(onLeft: () -> Unit) = action { generation, session ->
        stopPlayback(); if (!flush() || !current(generation, session)) return@action
        mutable.update { it.copy(screen = DictationScreen.HOME, draft = null, result = null, deleting = null) }; onLeft()
    }
    suspend fun prepareRestore() { stopPlayback(); clock.setActive(false, nowMs()); check(flush()) { "Dictation save failed" } }
    fun restored() {
        epoch++; stopPlayback(); clock.setActive(false, nowMs()); clock = PracticeClock()
        mutable.update { DictationUiState(tab = it.tab, entries = it.entries, drafts = it.drafts, attempts = it.attempts,
            notice = "学习数据已恢复，请重新打开听写轮次。") }
    }
    override fun onCleared() { pronunciation.close(); saves.close(); super.onCleared() }
    class Factory(private val repository: DictationRepository, private val vocabulary: VocabularyRepository,
        private val pronunciation: () -> OfflinePronunciation, private val operations: LearningDataCoordinator) : ViewModelProvider.Factory {
        @Suppress("UNCHECKED_CAST") override fun <T : ViewModel> create(modelClass: Class<T>): T = DictationViewModel(repository, vocabulary, pronunciation(), operations) as T
    }
}
