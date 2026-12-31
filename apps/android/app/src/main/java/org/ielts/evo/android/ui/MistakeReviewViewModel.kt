package org.ielts.evo.android.ui

import android.os.SystemClock
import androidx.lifecycle.*
import kotlinx.coroutines.*
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.flow.*
import org.ielts.evo.android.data.*
import org.ielts.evo.android.domain.*

enum class MistakeScreen { LIST, DETAIL, RETRY, RESULT }
data class MistakeUiState(val items: List<MistakeSummary> = emptyList(), val filter: String = "pending",
    val screen: MistakeScreen = MistakeScreen.LIST, val detail: MistakeDetail? = null,
    val draft: MistakeReviewDraft? = null, val result: MistakeReviewAttempt? = null,
    val busy: Boolean = false, val savedRevision: Long = 0, val elapsedMs: Long = 0,
    val saveError: String? = null, val error: String? = null, val deleting: Boolean = false, val confirming: Boolean = false)

class MistakeReviewViewModel(private val repository: MistakeReviewRepository,
    private val operations: LearningDataCoordinator, private val nowMs: () -> Long = SystemClock::elapsedRealtime) : ViewModel(), QuestionActions {
    private val mutableState = MutableStateFlow(MistakeUiState())
    val state = mutableState.asStateFlow()
    private var clock = PracticeClock()
    private var foreground = false
    private var obscured = false
    private var visible = false
    private data class Save(val draft: MistakeReviewDraft, val generation: Long, val done: CompletableDeferred<Boolean>? = null)
    private val saves = Channel<Save>(Channel.UNLIMITED)

    init {
        viewModelScope.launch { repository.mistakes.catch { mutableState.update { it.copy(error = "错题暂时无法读取，请重试。") } }
            .collect { rows -> mutableState.update { it.copy(items = rows) } } }
        viewModelScope.launch { operations.generation.drop(1).collect { restored() } }
        viewModelScope.launch {
            for (save in saves) {
                try {
                    check(save.generation == operations.generation.value)
                    repository.saveDraft(save.draft)
                    mutableState.update { if (it.draft?.id == save.draft.id && save.generation == operations.generation.value)
                        it.copy(savedRevision = maxOf(it.savedRevision, save.draft.practice.revision), saveError = null) else it }
                    save.done?.complete(true)
                } catch (cancelled: CancellationException) { save.done?.cancel(); throw cancelled }
                catch (_: Exception) {
                    mutableState.update { if (it.draft?.id == save.draft.id && save.generation == operations.generation.value)
                        it.copy(saveError = "保存失败，当前输入仍在。请重试。") else it }
                    save.done?.complete(false)
                }
            }
        }
        viewModelScope.launch {
            var ticks = 0
            while (true) {
                delay(1000)
                if (mutableState.value.screen == MistakeScreen.RETRY) {
                    mutableState.update { it.copy(elapsedMs = clock.elapsed(nowMs())) }
                    if (++ticks % 5 == 0 && !obscured && foreground && visible) edit { it }
                }
            }
        }
    }
    private fun reconcileClock() {
        val state = mutableState.value
        clock.setActive(!obscured && foreground && visible && state.screen == MistakeScreen.RETRY && !state.busy &&
            state.draft?.practice?.manuallyPaused == false, nowMs())
    }
    fun obscured(value: Boolean) { obscured = value; reconcileClock(); if (value) edit { it } }
    fun foreground(value: Boolean) { foreground = value; reconcileClock(); if (!value) edit { it } }
    fun visible(value: Boolean) { visible = value; reconcileClock(); if (!value) edit { it } }
    fun filter(value: String) { require(value in setOf("pending", "correct", "all")); mutableState.update { it.copy(filter = value) } }
    private fun edit(transform: (Draft) -> Draft) {
        val current = mutableState.value
        val draft = current.draft ?: return
        if (current.busy || current.screen != MistakeScreen.RETRY) return
        val changed = draft.copy(practice = transform(draft.practice).copy(revision = draft.practice.revision + 1,
            durationMs = clock.elapsed(nowMs())))
        mutableState.update { it.copy(draft = changed, elapsedMs = changed.practice.durationMs) }
        saves.trySend(Save(changed, operations.generation.value))
    }
    override fun answer(questionId: String, value: String) = edit { it.copy(answers = it.answers + (questionId to listOf(value)), currentQuestionId = questionId) }
    override fun mark(questionId: String) = edit { it.copy(marked = if (questionId in it.marked) it.marked - questionId else it.marked + questionId) }
    override fun focusQuestion(questionId: String) {
        val draft = state.value.draft?.practice ?: return
        if (draft.currentQuestionId != questionId || draft.pane != "questions")
            edit { it.copy(currentQuestionId = questionId, pane = "questions") }
    }
    override fun selectMany(group: QuestionGroup, value: String) {
        val draft = state.value.draft?.practice ?: return
        val chosen = group.questions.flatMap { draft.answers[it.id].orEmpty() }.filter(String::isNotBlank).distinct().toMutableList()
        if (!chosen.remove(value)) { if (chosen.size >= group.selectionLimit) return; chosen.add(value) }
        edit { it.copy(answers = it.answers + group.questions.mapIndexed { i, q -> q.id to listOfNotNull(chosen.getOrNull(i)) }) }
    }
    fun pane(value: String) = edit { it.copy(pane = value) }
    fun scroll(pane: String, index: Int, offset: Int) {
        val draft = state.value.draft?.practice ?: return
        if (pane == "passage" && (draft.passageIndex != index || draft.passageOffset != offset)) edit { it.copy(passageIndex = index, passageOffset = offset) }
        if (pane == "questions" && (draft.questionIndex != index || draft.questionOffset != offset)) edit { it.copy(questionIndex = index, questionOffset = offset) }
    }
    fun pause() {
        if (state.value.busy || state.value.screen != MistakeScreen.RETRY) return
        // Freeze first so the persisted duration and the stopped clock share one boundary.
        if (state.value.draft?.practice?.manuallyPaused == false) clock.setActive(false, nowMs())
        edit { it.copy(manuallyPaused = !it.manuallyPaused) }
        reconcileClock()
    }
    fun retrySave() = edit { it }
    fun dismissError() { mutableState.update { it.copy(error = null) } }

    private fun action(block: suspend (Long) -> Unit) = viewModelScope.launch {
        if (state.value.busy || operations.operation.value != null) return@launch
        val generation = operations.generation.value
        mutableState.update { it.copy(busy = true) }; reconcileClock()
        try { block(generation) }
        catch (cancelled: CancellationException) { throw cancelled }
        catch (_: Exception) { if (generation == operations.generation.value) mutableState.update { it.copy(error = "操作未完成，已保存的数据保持不变。请重试。") } }
        finally { if (generation == operations.generation.value) mutableState.update { it.copy(busy = false) }; reconcileClock() }
    }
    fun open(id: String) = action { generation ->
        val detail = repository.detail(id)
        if (generation == operations.generation.value) mutableState.update { it.copy(screen = MistakeScreen.DETAIL, detail = detail, draft = null, result = null) }
    }
    fun beginRetry() = action { generation ->
        val detail = repository.openDraft(requireNotNull(state.value.detail).entry.id)
        if (generation == operations.generation.value) {
            val draft = requireNotNull(detail.draft)
            clock = PracticeClock(draft.practice.durationMs)
            mutableState.update { it.copy(screen = MistakeScreen.RETRY, detail = detail, draft = draft, result = null,
                savedRevision = draft.practice.revision, elapsedMs = draft.practice.durationMs, saveError = null) }
        }
    }
    private suspend fun flush(): Boolean {
        val draft = state.value.draft ?: return true
        val changed = draft.copy(practice = draft.practice.copy(revision = draft.practice.revision + 1, durationMs = clock.elapsed(nowMs())))
        mutableState.update { it.copy(draft = changed, elapsedMs = changed.practice.durationMs) }
        val completion = CompletableDeferred<Boolean>()
        saves.send(Save(changed, operations.generation.value, completion))
        return completion.await()
    }
    fun requestSubmit() { if (!state.value.busy) mutableState.update { it.copy(confirming = true) } }
    fun cancelSubmit() { if (!state.value.busy) mutableState.update { it.copy(confirming = false) } }
    fun submit() = action { generation ->
        if (!flush()) return@action
        val result = repository.submit(requireNotNull(state.value.draft))
        val detail = repository.detail(result.mistakeId)
        if (generation == operations.generation.value) mutableState.update { it.copy(screen = MistakeScreen.RESULT,
            result = result, detail = detail, draft = null, confirming = false) }
    }
    fun showResult(result: MistakeReviewAttempt) {
        if (!state.value.busy) mutableState.update { it.copy(screen = MistakeScreen.RESULT, result = result) }
    }
    fun requestDelete() { if (!state.value.busy) mutableState.update { it.copy(deleting = true) } }
    fun cancelDelete() { if (!state.value.busy) mutableState.update { it.copy(deleting = false) } }
    fun delete() = action { generation ->
        repository.delete(requireNotNull(state.value.detail).entry.id)
        if (generation == operations.generation.value) mutableState.update { it.copy(screen = MistakeScreen.LIST,
            detail = null, draft = null, result = null, deleting = false) }
    }
    fun back(onLibrary: () -> Unit) = action { generation ->
        if (state.value.screen == MistakeScreen.RETRY && !flush()) return@action
        if (generation != operations.generation.value) return@action
        when (state.value.screen) {
            MistakeScreen.LIST -> onLibrary()
            MistakeScreen.RETRY, MistakeScreen.RESULT -> {
                val detail = repository.detail(requireNotNull(state.value.detail).entry.id)
                if (generation == operations.generation.value) mutableState.update { it.copy(screen = MistakeScreen.DETAIL,
                    detail = detail, draft = null, result = null, confirming = false) }
            }
            MistakeScreen.DETAIL -> mutableState.update { it.copy(screen = MistakeScreen.LIST, detail = null, draft = null, result = null) }
        }
    }
    fun leave(onLeft: () -> Unit) = action { generation ->
        if (state.value.screen == MistakeScreen.RETRY && !flush()) return@action
        if (generation == operations.generation.value) {
            mutableState.update { it.copy(screen = MistakeScreen.LIST, detail = null, draft = null, result = null) }; onLeft()
        }
    }
    suspend fun prepareRestore() { check(flush()) { "Review save failed" } }
    fun restored() {
        clock.setActive(false, nowMs()); clock = PracticeClock()
        mutableState.update { MistakeUiState(items = it.items, filter = it.filter) }
    }
    class Factory(private val repository: MistakeReviewRepository, private val operations: LearningDataCoordinator) : ViewModelProvider.Factory {
        @Suppress("UNCHECKED_CAST") override fun <T : ViewModel> create(modelClass: Class<T>): T = MistakeReviewViewModel(repository, operations) as T
    }
}
