package org.ielts.evo.android.ui

import android.os.SystemClock
import androidx.lifecycle.ViewModel
import androidx.lifecycle.ViewModelProvider
import androidx.lifecycle.viewModelScope
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import org.ielts.evo.android.data.*
import org.ielts.evo.android.domain.*

enum class Screen { LIBRARY, PRACTICE, HISTORY, REVIEW, SETTINGS }

data class HistoryManagementState(
    val managing: Boolean = false,
    val selectedIds: Set<String> = emptySet(),
    val pending: List<AttemptSummary> = emptyList(),
    val error: String? = null,
    val notice: String? = null,
)

data class EvoUiState(
    val loading: Boolean = true,
    val screen: Screen = Screen.LIBRARY,
    val assets: List<ReadingAsset> = emptyList(),
    val drafts: List<DraftSummary> = emptyList(),
    val history: List<AttemptSummary> = emptyList(),
    val historyManagement: HistoryManagementState = HistoryManagementState(),
    val session: PracticeSession? = null,
    val review: Attempt? = null,
    val theme: String = "system",
    val query: String = "",
    val category: String = "全部",
    val busy: Boolean = false,
    val elapsedMs: Long = 0,
    val savedRevision: Long = 0,
    val saveError: String? = null,
    val error: String? = null,
    val jumpSerial: Long = 0,
)

class EvoViewModel(
    private val repository: ReadingRepository,
    private val preferences: DisplayPreferences,
    private val nowMs: () -> Long = SystemClock::elapsedRealtime,
) : ViewModel() {
    private val mutableState = MutableStateFlow(EvoUiState())
    val state = mutableState.asStateFlow()
    private data class Save(val draft: Draft?, val completion: CompletableDeferred<Boolean>? = null)
    private val saves = Channel<Save>(Channel.UNLIMITED)
    private var foreground = false
    private var clock = PracticeClock()

    init {
        viewModelScope.launch {
            for (request in saves) {
                if (request.draft == null) { request.completion?.complete(true); continue }
                try {
                    repository.saveDraft(request.draft)
                    mutableState.update { current ->
                        if (current.session?.draft?.id == request.draft.id)
                            current.copy(savedRevision = maxOf(current.savedRevision, request.draft.revision), saveError = null)
                        else current
                    }
                    request.completion?.complete(true)
                } catch (cancelled: CancellationException) { throw cancelled }
                catch (_: Exception) {
                    mutableState.update { current ->
                        if (current.session?.draft?.id == request.draft.id) current.copy(saveError = "保存失败，当前输入仍在。请重试。") else current
                    }
                    request.completion?.complete(false)
                }
            }
        }
        viewModelScope.launch { repository.drafts.collect { rows -> mutableState.update { it.copy(drafts = rows) } } }
        viewModelScope.launch {
            repository.history.collect { rows ->
                val ids = rows.map { it.id }.toSet()
                mutableState.update { current ->
                    val management = current.historyManagement
                    current.copy(history = rows, historyManagement = management.copy(
                        selectedIds = management.selectedIds.intersect(ids),
                        managing = management.managing && (rows.isNotEmpty() || management.pending.isNotEmpty()),
                    ))
                }
            }
        }
        viewModelScope.launch { preferences.theme.collect { theme -> mutableState.update { it.copy(theme = theme) } } }
        reload()
        viewModelScope.launch {
            var ticks = 0
            while (true) {
                delay(1000)
                if (mutableState.value.session != null && mutableState.value.screen == Screen.PRACTICE) {
                    mutableState.update { it.copy(elapsedMs = clock.elapsed(nowMs())) }
                    if (++ticks % 5 == 0 && foreground && !mutableState.value.busy && !mutableState.value.session!!.draft.manuallyPaused) {
                        edit { it }
                    }
                }
            }
        }
    }

    fun reload() = viewModelScope.launch {
        mutableState.update { it.copy(loading = true, error = null) }
        try { val assets = repository.assets(); mutableState.update { it.copy(loading = false, assets = assets) } }
        catch (e: Exception) { if (e is CancellationException) throw e; mutableState.update { it.copy(loading = false, error = "题库读取失败，请重试。") } }
    }

    fun search(value: String) { mutableState.update { it.copy(query = value) } }
    fun category(value: String) { mutableState.update { it.copy(category = value) } }
    fun dismissError() { mutableState.update { it.copy(error = null) } }

    fun manageHistory() {
        val current = mutableState.value
        if (current.screen != Screen.HISTORY || current.busy || current.history.isEmpty() || current.historyManagement.pending.isNotEmpty()) return
        mutableState.update { it.copy(historyManagement = HistoryManagementState(managing = true)) }
    }

    fun finishHistoryManagement() {
        val current = mutableState.value
        if (!current.busy && current.historyManagement.pending.isEmpty())
            mutableState.update { it.copy(historyManagement = HistoryManagementState()) }
    }

    fun toggleHistorySelection(id: String) {
        val current = mutableState.value
        val management = current.historyManagement
        if (current.screen != Screen.HISTORY || current.busy || !management.managing || management.pending.isNotEmpty() || current.history.none { it.id == id }) return
        val selected = management.selectedIds
        mutableState.update { it.copy(historyManagement = management.copy(
            selectedIds = if (id in selected) selected - id else selected + id,
        )) }
    }

    fun toggleAllHistory() {
        val current = mutableState.value
        val management = current.historyManagement
        if (current.screen != Screen.HISTORY || current.busy || !management.managing || management.pending.isNotEmpty()) return
        val ids = current.history.map { it.id }.toSet()
        mutableState.update { it.copy(historyManagement = management.copy(
            selectedIds = if (management.selectedIds == ids) emptySet() else ids,
        )) }
    }

    fun requestHistoryDelete(id: String? = null) {
        val current = mutableState.value
        val management = current.historyManagement
        if (current.screen != Screen.HISTORY || current.busy || management.pending.isNotEmpty()) return
        val ids = id?.let { setOf(it) } ?: management.selectedIds
        val pending = current.history.filter { it.id in ids }
        if (pending.isEmpty()) return
        mutableState.update { it.copy(historyManagement = management.copy(pending = pending, error = null, notice = null)) }
    }

    fun cancelHistoryDelete() {
        if (!mutableState.value.busy) mutableState.update {
            it.copy(historyManagement = it.historyManagement.copy(pending = emptyList(), error = null))
        }
    }

    fun deleteHistory() = viewModelScope.launch {
        val current = mutableState.value
        val pending = current.historyManagement.pending
        if (current.busy || current.screen != Screen.HISTORY || pending.isEmpty()) return@launch
        mutableState.update { it.copy(busy = true, historyManagement = it.historyManagement.copy(error = null)) }
        try {
            val deleted = repository.deleteAttempts(pending.map { it.id }.toSet())
            // The Room history flow is the sole source of records and counts.
            mutableState.update { it.copy(busy = false, historyManagement = HistoryManagementState(
                notice = if (deleted == 0) "所选记录已不存在。" else "已删除 $deleted 条练习记录。",
            )) }
        } catch (error: Exception) {
            if (error is CancellationException) throw error
            mutableState.update { it.copy(busy = false, historyManagement = it.historyManagement.copy(
                error = "删除失败，记录未更改。请重试。",
            )) }
        }
    }

    fun back() {
        val current = mutableState.value
        if (current.busy) return
        when {
            current.historyManagement.pending.isNotEmpty() -> cancelHistoryDelete()
            current.screen == Screen.HISTORY && current.historyManagement.managing -> finishHistoryManagement()
            else -> navigate(if (current.screen == Screen.REVIEW) Screen.HISTORY else Screen.LIBRARY)
        }
    }

    fun open(assetId: String) = viewModelScope.launch {
        if (mutableState.value.busy) return@launch
        mutableState.update { it.copy(busy = true, error = null) }
        try {
            val session = repository.openDraft(assetId)
            clock = PracticeClock(session.draft.durationMs)
            clock.setActive(foreground && !session.draft.manuallyPaused, nowMs())
            mutableState.update { it.copy(screen = Screen.PRACTICE, session = session, review = null, busy = false,
                elapsedMs = session.draft.durationMs, savedRevision = session.draft.revision, saveError = null, jumpSerial = 0) }
        } catch (e: Exception) { if (e is CancellationException) throw e; mutableState.update { it.copy(busy = false, error = "无法打开练习，请重试。") } }
    }

    private fun edit(transform: (Draft) -> Draft) {
        val current = mutableState.value
        val session = current.session ?: return
        if (current.busy || current.screen != Screen.PRACTICE) return
        val draft = transform(session.draft).copy(revision = session.draft.revision + 1, durationMs = clock.elapsed(nowMs()))
        mutableState.update { it.copy(session = session.copy(draft = draft), elapsedMs = draft.durationMs) }
        saves.trySend(Save(draft))
    }

    fun answer(questionId: String, value: String) = edit { it.copy(answers = it.answers + (questionId to listOf(value)), currentQuestionId = questionId) }
    fun focusQuestion(questionId: String) {
        val draft = mutableState.value.session?.draft ?: return
        if (draft.pane != "questions" || draft.currentQuestionId != questionId)
            edit { it.copy(pane = "questions", currentQuestionId = questionId) }
    }
    fun selectMany(group: QuestionGroup, value: String) {
        val draft = mutableState.value.session?.draft ?: return
        val selected = group.questions.flatMap { draft.answers[it.id].orEmpty() }.filter(String::isNotBlank).distinct().toMutableList()
        if (!selected.remove(value)) {
            if (selected.size >= group.selectionLimit) return
            selected.add(value)
        }
        edit { old -> old.copy(answers = old.answers + group.questions.mapIndexed { i, q -> q.id to listOfNotNull(selected.getOrNull(i)) }) }
    }
    fun mark(questionId: String) = edit { it.copy(marked = if (questionId in it.marked) it.marked - questionId else it.marked + questionId) }
    fun pane(value: String) = transition { it.copy(pane = value) }
    fun scroll(pane: String, index: Int, offset: Int) {
        val draft = mutableState.value.session?.draft ?: return
        if (pane == "passage" && (draft.passageIndex != index || draft.passageOffset != offset)) edit { it.copy(passageIndex = index, passageOffset = offset) }
        if (pane == "questions" && (draft.questionIndex != index || draft.questionOffset != offset)) edit { it.copy(questionIndex = index, questionOffset = offset) }
    }
    fun jump(questionId: String) = transition(jump = true) { it.copy(pane = "questions", currentQuestionId = questionId) }

    private fun transition(jump: Boolean = false, transform: (Draft) -> Draft) = viewModelScope.launch {
        val current = mutableState.value
        val session = current.session ?: return@launch
        if (current.busy || current.screen != Screen.PRACTICE) return@launch
        mutableState.update { it.copy(busy = true) }
        val saved = flush(session.draft)
        mutableState.update { it.copy(busy = false) }
        reconcileClock()
        if (saved) {
            edit(transform)
            if (jump) mutableState.update { it.copy(jumpSerial = it.jumpSerial + 1) }
        }
    }
    fun consumeJump(serial: Long) {
        mutableState.update { if (it.jumpSerial == serial) it.copy(jumpSerial = 0) else it }
    }

    fun togglePause() {
        val draft = mutableState.value.session?.draft ?: return
        if (mutableState.value.busy) return
        clock.setActive(foreground && draft.manuallyPaused, nowMs())
        edit { it.copy(manuallyPaused = !it.manuallyPaused) }
    }
    fun foreground(active: Boolean) {
        foreground = active
        reconcileClock()
        if (!active) edit { it }
    }

    private fun reconcileClock() {
        val current = mutableState.value
        clock.setActive(
            foreground && current.screen == Screen.PRACTICE && !current.busy && current.session?.draft?.manuallyPaused == false,
            nowMs(),
        )
    }
    fun retrySave() = edit { it }

    private suspend fun flush(draft: Draft): Boolean {
        val result = CompletableDeferred<Boolean>()
        saves.send(Save(draft, result))
        return result.await()
    }

    suspend fun prepareRestore() {
        check(mutableState.value.screen == Screen.SETTINGS && mutableState.value.session == null && !mutableState.value.busy)
        val barrier = CompletableDeferred<Boolean>()
        saves.send(Save(null, barrier))
        check(barrier.await())
    }

    fun restored() {
        clock = PracticeClock()
        mutableState.update { it.copy(session = null, review = null, historyManagement = HistoryManagementState(),
            savedRevision = 0, saveError = null, elapsedMs = 0, error = null, jumpSerial = 0) }
    }

    fun navigate(target: Screen) = viewModelScope.launch {
        val current = mutableState.value
        if (current.busy || current.historyManagement.pending.isNotEmpty() || current.screen == target) return@launch
        if (current.screen == Screen.PRACTICE && current.session != null) {
            clock.setActive(false, nowMs())
            val draft = current.session.draft.copy(durationMs = clock.elapsed(nowMs()), revision = current.session.draft.revision + 1)
            mutableState.update { it.copy(busy = true, session = current.session.copy(draft = draft)) }
            if (!flush(draft)) {
                mutableState.update { it.copy(busy = false) }
                clock.setActive(foreground && !draft.manuallyPaused, nowMs())
                return@launch
            }
        }
        mutableState.update { it.copy(screen = target, session = null, review = null, busy = false,
            historyManagement = HistoryManagementState()) }
    }

    fun submit() = viewModelScope.launch {
        val current = mutableState.value
        val session = current.session ?: return@launch
        if (current.busy) return@launch
        clock.setActive(false, nowMs())
        val draft = session.draft.copy(durationMs = clock.elapsed(nowMs()), revision = session.draft.revision + 1)
        mutableState.update { it.copy(busy = true, session = session.copy(draft = draft)) }
        if (!flush(draft)) {
            mutableState.update { it.copy(busy = false) }
            clock.setActive(foreground && !draft.manuallyPaused, nowMs())
            return@launch
        }
        try {
            val result = repository.submit(draft)
            mutableState.update { it.copy(screen = Screen.REVIEW, review = result, session = null, busy = false) }
        } catch (e: Exception) {
            if (e is CancellationException) throw e
            mutableState.update { it.copy(busy = false, error = "提交失败，草稿已保留。请重试。") }
            clock.setActive(foreground && !draft.manuallyPaused, nowMs())
        }
    }

    fun review(id: String) = viewModelScope.launch {
        val current = mutableState.value
        if (current.busy || current.historyManagement.managing || current.historyManagement.pending.isNotEmpty()) return@launch
        mutableState.update { it.copy(busy = true) }
        try { val attempt = repository.attempt(id); mutableState.update { it.copy(screen = Screen.REVIEW, review = attempt, busy = false) } }
        catch (e: Exception) { if (e is CancellationException) throw e; mutableState.update { it.copy(busy = false, error = "记录读取失败，请重试。") } }
    }

    fun theme(value: String) = viewModelScope.launch {
        try { preferences.setTheme(value) }
        catch (e: Exception) { if (e is CancellationException) throw e; mutableState.update { it.copy(error = "显示设置保存失败，请重试。") } }
    }

    class Factory(private val repository: ReadingRepository, private val preferences: DisplayPreferences) : ViewModelProvider.Factory {
        @Suppress("UNCHECKED_CAST")
        override fun <T : ViewModel> create(modelClass: Class<T>): T = EvoViewModel(repository, preferences) as T
    }
}
