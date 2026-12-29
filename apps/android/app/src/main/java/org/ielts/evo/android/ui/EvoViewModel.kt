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

enum class Screen { LIBRARY, PRACTICE, HISTORY, REVIEW, MISTAKES, VOCABULARY, SETTINGS }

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
    val sets: List<ReadingSetSnapshot> = emptyList(),
    val setDrafts: Map<String, SetDraft> = emptyMap(),
    val librarySets: Boolean = false,
    val setSession: SetPracticeSession? = null,
    val setReview: SetAttempt? = null,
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
    private val setRepository: ReadingSetRepository? = null,
) : ViewModel(), QuestionActions {
    private val mutableState = MutableStateFlow(EvoUiState())
    val state = mutableState.asStateFlow()
    private data class Save(val draft: Draft?, val completion: CompletableDeferred<Boolean>? = null, val setDraft: SetDraft? = null)
    private val saves = Channel<Save>(Channel.UNLIMITED)
    private var foreground = false
    private var clock = PracticeClock()

    init {
        viewModelScope.launch {
            for (request in saves) {
                if (request.draft == null) { request.completion?.complete(true); continue }
                try {
                    if (request.setDraft != null) requireNotNull(setRepository).saveDraft(request.setDraft)
                    else repository.saveDraft(request.draft)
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
                val ids = rows.map { it.key }.toSet()
                mutableState.update { current ->
                    val management = current.historyManagement
                    current.copy(history = rows, historyManagement = management.copy(
                        selectedIds = management.selectedIds.intersect(ids),
                        managing = management.managing && (rows.isNotEmpty() || management.pending.isNotEmpty()),
                    ))
                }
            }
        }
        setRepository?.let { sets -> viewModelScope.launch {
            sets.drafts.collect { rows -> mutableState.update { it.copy(setDrafts = rows.associate { row ->
                row.setId to EvoJson.decodeFromString<SetDraft>(row.draftJson)
            }) } }
        } }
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
        try {
            val assets = repository.assets()
            val sets = setRepository?.sets().orEmpty()
            mutableState.update { it.copy(loading = false, assets = assets, sets = sets) }
        }
        catch (e: Exception) { if (e is CancellationException) throw e; mutableState.update { it.copy(loading = false, error = "题库读取失败，请重试。") } }
    }

    fun librarySets(value: Boolean) { mutableState.update { it.copy(librarySets = value) } }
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

    fun toggleHistorySelection(id: String, kind: String = "passage") {
        val key = "$kind:$id"
        val current = mutableState.value
        val management = current.historyManagement
        if (current.screen != Screen.HISTORY || current.busy || !management.managing || management.pending.isNotEmpty() || current.history.none { it.key == key }) return
        val selected = management.selectedIds
        mutableState.update { it.copy(historyManagement = management.copy(
            selectedIds = if (key in selected) selected - key else selected + key,
        )) }
    }

    fun toggleAllHistory() {
        val current = mutableState.value
        val management = current.historyManagement
        if (current.screen != Screen.HISTORY || current.busy || !management.managing || management.pending.isNotEmpty()) return
        val ids = current.history.map { it.key }.toSet()
        mutableState.update { it.copy(historyManagement = management.copy(
            selectedIds = if (management.selectedIds == ids) emptySet() else ids,
        )) }
    }

    fun requestHistoryDelete(id: String? = null, kind: String = "passage") {
        val current = mutableState.value
        val management = current.historyManagement
        if (current.screen != Screen.HISTORY || current.busy || management.pending.isNotEmpty()) return
        val ids = id?.let { setOf("$kind:$it") } ?: management.selectedIds
        val pending = current.history.filter { it.key in ids }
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
            val deleted = repository.deleteHistory(pending)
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
            mutableState.update { it.copy(screen = Screen.PRACTICE, session = session, setSession = null, setReview = null, review = null, busy = false,
                elapsedMs = session.draft.durationMs, savedRevision = session.draft.revision, saveError = null, jumpSerial = 0) }
        } catch (e: Exception) { if (e is CancellationException) throw e; mutableState.update { it.copy(busy = false, error = "无法打开练习，请重试。") } }
    }

    fun openSet(setId: String) = viewModelScope.launch {
        if (mutableState.value.busy) return@launch
        mutableState.update { it.copy(busy = true, error = null) }
        try {
            val session = requireNotNull(setRepository).openDraft(setId)
            clock = PracticeClock(session.draft.durationMs)
            clock.setActive(foreground && !session.draft.manuallyPaused, nowMs())
            mutableState.update { it.copy(screen = Screen.PRACTICE, setSession = session, session = session.active(),
                review = null, setReview = null, busy = false, elapsedMs = session.draft.durationMs,
                savedRevision = session.draft.revision, saveError = null, jumpSerial = 0) }
        } catch (e: Exception) {
            if (e is CancellationException) throw e
            mutableState.update { it.copy(busy = false, error = "无法打开套题，请重试。") }
        }
    }

    private fun EvoUiState.withDraft(draft: Draft): EvoUiState {
        val updatedSet = setSession?.let { it.copy(draft = it.draft.updated(draft)) }
        return copy(session = session?.copy(draft = draft), setSession = updatedSet, elapsedMs = draft.durationMs)
    }

    private fun edit(transform: (Draft) -> Draft) {
        val current = mutableState.value
        val session = current.session ?: return
        if (current.busy || current.screen != Screen.PRACTICE) return
        val draft = transform(session.draft).copy(revision = session.draft.revision + 1, durationMs = clock.elapsed(nowMs()))
        mutableState.update { it.withDraft(draft) }
        saves.trySend(Save(draft, setDraft = mutableState.value.setSession?.draft))
    }

    override fun answer(questionId: String, value: String) = edit { it.copy(answers = it.answers + (questionId to listOf(value)), currentQuestionId = questionId) }
    override fun focusQuestion(questionId: String) {
        val draft = mutableState.value.session?.draft ?: return
        if (draft.pane != "questions" || draft.currentQuestionId != questionId)
            edit { it.copy(pane = "questions", currentQuestionId = questionId) }
    }
    override fun selectMany(group: QuestionGroup, value: String) {
        val draft = mutableState.value.session?.draft ?: return
        val selected = group.questions.flatMap { draft.answers[it.id].orEmpty() }.filter(String::isNotBlank).distinct().toMutableList()
        if (!selected.remove(value)) {
            if (selected.size >= group.selectionLimit) return
            selected.add(value)
        }
        edit { old -> old.copy(answers = old.answers + group.questions.mapIndexed { i, q -> q.id to listOfNotNull(selected.getOrNull(i)) }) }
    }
    override fun mark(questionId: String) = edit { it.copy(marked = if (questionId in it.marked) it.marked - questionId else it.marked + questionId) }
    fun pane(value: String) = transition { it.copy(pane = value) }
    fun scroll(pane: String, index: Int, offset: Int, assetId: String? = null) {
        val draft = mutableState.value.session?.draft ?: return
        if (assetId != null && assetId != draft.assetId) return
        if (pane == "passage" && (draft.passageIndex != index || draft.passageOffset != offset)) edit { it.copy(passageIndex = index, passageOffset = offset) }
        if (pane == "questions" && (draft.questionIndex != index || draft.questionOffset != offset)) edit { it.copy(questionIndex = index, questionOffset = offset) }
    }
    fun jump(questionId: String) = transition(jump = true) { it.copy(pane = "questions", currentQuestionId = questionId) }

    fun switchPassage(assetId: String, questionId: String? = null) = viewModelScope.launch {
        val current = mutableState.value
        val session = current.setSession ?: return@launch
        if (current.busy || current.screen != Screen.PRACTICE || assetId !in session.draft.passages) return@launch
        if (assetId == session.draft.activeAssetId) {
            if (questionId != null) jump(questionId)
            return@launch
        }
        mutableState.update { it.copy(busy = true) }
        if (!flush(requireNotNull(current.session).draft)) {
            mutableState.update { it.copy(busy = false) }; reconcileClock(); return@launch
        }
        var draft = session.draft.copy(activeAssetId = assetId, revision = session.draft.revision + 1,
            durationMs = clock.elapsed(nowMs()))
        if (questionId != null) draft = draft.updated(draft.passageDraft().copy(pane = "questions", currentQuestionId = questionId))
        val next = session.copy(draft = draft)
        mutableState.update { it.copy(setSession = next, session = next.active(), busy = false,
            elapsedMs = draft.durationMs, jumpSerial = if (questionId == null) 0 else it.jumpSerial + 1) }
        saves.trySend(Save(next.active().draft, setDraft = draft))
        reconcileClock()
    }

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
        saves.send(Save(draft, result, mutableState.value.setSession?.draft?.updated(draft)))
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
        mutableState.update { it.copy(session = null, review = null, setSession = null, setReview = null, historyManagement = HistoryManagementState(),
            savedRevision = 0, saveError = null, elapsedMs = 0, error = null, jumpSerial = 0) }
    }

    fun navigate(target: Screen) = viewModelScope.launch {
        val current = mutableState.value
        if (current.busy || current.historyManagement.pending.isNotEmpty() || current.screen == target) return@launch
        if (current.screen == Screen.PRACTICE && current.session != null) {
            clock.setActive(false, nowMs())
            val draft = current.session.draft.copy(durationMs = clock.elapsed(nowMs()), revision = current.session.draft.revision + 1)
            mutableState.update { it.withDraft(draft).copy(busy = true) }
            if (!flush(draft)) {
                mutableState.update { it.copy(busy = false) }
                clock.setActive(foreground && !draft.manuallyPaused, nowMs())
                return@launch
            }
        }
        mutableState.update { it.copy(screen = target, session = null, review = null, setSession = null, setReview = null, busy = false,
            historyManagement = HistoryManagementState()) }
    }

    fun submit() = viewModelScope.launch {
        val current = mutableState.value
        val session = current.session ?: return@launch
        if (current.busy) return@launch
        clock.setActive(false, nowMs())
        val draft = session.draft.copy(durationMs = clock.elapsed(nowMs()), revision = session.draft.revision + 1)
        mutableState.update { it.withDraft(draft).copy(busy = true) }
        if (!flush(draft)) {
            mutableState.update { it.copy(busy = false) }
            clock.setActive(foreground && !draft.manuallyPaused, nowMs())
            return@launch
        }
        try {
            val setDraft = mutableState.value.setSession?.draft
            val setResult = setDraft?.let { requireNotNull(setRepository).submit(it) }
            val result = setResult?.passageAttempt(setResult.snapshot.assets.first().id) ?: repository.submit(draft)
            mutableState.update { it.copy(screen = Screen.REVIEW, review = result, setReview = setResult,
                session = null, setSession = null, busy = false) }
        } catch (e: Exception) {
            if (e is CancellationException) throw e
            mutableState.update { it.copy(busy = false, error = "提交失败，草稿已保留。请重试。") }
            clock.setActive(foreground && !draft.manuallyPaused, nowMs())
        }
    }

    fun review(id: String, kind: String = "passage") = viewModelScope.launch {
        val current = mutableState.value
        if (current.busy || current.historyManagement.managing || current.historyManagement.pending.isNotEmpty()) return@launch
        mutableState.update { it.copy(busy = true) }
        try {
            val set = if (kind == "set") requireNotNull(setRepository).attempt(id) else null
            val attempt = set?.passageAttempt(set.snapshot.assets.first().id) ?: repository.attempt(id)
            mutableState.update { it.copy(screen = Screen.REVIEW, review = attempt, setReview = set, busy = false) }
        }
        catch (e: Exception) { if (e is CancellationException) throw e; mutableState.update { it.copy(busy = false, error = "记录读取失败，请重试。") } }
    }

    fun reviewPassage(assetId: String) {
        val set = mutableState.value.setReview ?: return
        if (set.snapshot.assets.any { it.id == assetId }) mutableState.update { it.copy(review = set.passageAttempt(assetId)) }
    }

    fun theme(value: String) = viewModelScope.launch {
        try { preferences.setTheme(value) }
        catch (e: Exception) { if (e is CancellationException) throw e; mutableState.update { it.copy(error = "显示设置保存失败，请重试。") } }
    }

    class Factory(private val repository: ReadingRepository, private val preferences: DisplayPreferences,
        private val sets: ReadingSetRepository? = null) : ViewModelProvider.Factory {
        @Suppress("UNCHECKED_CAST")
        override fun <T : ViewModel> create(modelClass: Class<T>): T = EvoViewModel(repository, preferences, setRepository = sets) as T
    }
}
