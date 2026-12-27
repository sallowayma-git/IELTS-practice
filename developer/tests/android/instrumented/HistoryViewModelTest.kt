package org.ielts.evo.android

import androidx.lifecycle.ViewModelProvider
import androidx.lifecycle.ViewModelStore
import androidx.test.core.app.ApplicationProvider
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.test.*
import org.ielts.evo.android.data.*
import org.ielts.evo.android.domain.*
import org.ielts.evo.android.ui.*
import org.junit.Assert.*
import org.junit.Test

@OptIn(ExperimentalCoroutinesApi::class)
class HistoryViewModelTest {
    private class Repository : ReadingRepository {
        val asset = ReadingAsset(1, "asset", "Title", "P1", "high", SourceInfo("commit", "path", "hash"), emptyList(), emptyList())
        override val drafts = MutableStateFlow(listOf(DraftSummary(asset.id, "draft", "time")))
        override val history = MutableStateFlow((1..3).map { row(it.toString()) })
        var fail = false
        var gate: CompletableDeferred<Unit>? = null
        var calls = 0
        var deleted = emptySet<String>()
        var publish = true
        fun row(id: String) = AttemptSummary(id, asset.id, asset.title, "2026-12-22T00:00:00Z", 1.0, 13.0, 1000)
        override suspend fun assets() = listOf(asset)
        override suspend fun openDraft(assetId: String): PracticeSession = error("Unused")
        override suspend fun saveDraft(draft: Draft) = error("Unused")
        override suspend fun submit(draft: Draft): Attempt = error("Unused")
        override suspend fun attempt(id: String): Attempt = error("Unused")
        override suspend fun deleteAttempts(ids: Set<String>): Int {
            calls++; gate?.await()
            if (fail) error("Simulated persistence failure")
            deleted = ids
            val count = history.value.count { it.id in ids }
            if (publish) history.value = history.value.filterNot { it.id in ids }
            return count
        }
    }

    private fun exercise(test: suspend TestScope.(Repository, EvoViewModel) -> Unit) = runTest {
        Dispatchers.setMain(StandardTestDispatcher(testScheduler))
        val store = ViewModelStore()
        try {
            val app = ApplicationProvider.getApplicationContext<EvoApplication>()
            val repo = Repository()
            val model = ViewModelProvider(store, EvoViewModel.Factory(repo, app.preferences))[EvoViewModel::class.java]
            runCurrent(); model.navigate(Screen.HISTORY); runCurrent()
            test(repo, model)
        } finally { store.clear(); runCurrent(); Dispatchers.resetMain() }
    }

    @Test fun confirmationFreezesIdsAndCancellationKeepsSelection() = exercise { repo, model ->
        model.manageHistory(); model.toggleAllHistory()
        assertEquals(setOf("passage:1", "passage:2", "passage:3"), model.state.value.historyManagement.selectedIds)
        model.toggleAllHistory()
        assertTrue(model.state.value.historyManagement.selectedIds.isEmpty())
        model.toggleHistorySelection("1"); model.toggleHistorySelection("2")
        model.requestHistoryDelete()
        repo.history.value += repo.row("4"); runCurrent()
        model.toggleAllHistory(); model.toggleHistorySelection("3")
        assertEquals(listOf("1", "2"), model.state.value.historyManagement.pending.map { it.id })
        model.back()
        assertTrue(model.state.value.historyManagement.pending.isEmpty())
        assertEquals(setOf("passage:1", "passage:2"), model.state.value.historyManagement.selectedIds)
        assertEquals(0, repo.calls)
        assertEquals(4, model.state.value.history.size)
        model.back()
        assertFalse(model.state.value.historyManagement.managing)
        assertEquals(Screen.HISTORY, model.state.value.screen)
        model.back(); runCurrent()
        assertEquals(Screen.LIBRARY, model.state.value.screen)
    }

    @Test fun failureAndDuplicateActionsKeepRecordsUntilRetryCommits() = exercise { repo, model ->
        val drafts = model.state.value.drafts
        model.manageHistory(); model.toggleAllHistory(); model.requestHistoryDelete()
        repo.fail = true; model.deleteHistory(); runCurrent()
        assertNotNull(model.state.value.historyManagement.error)
        assertEquals(3, model.state.value.history.size)
        assertEquals(3, model.state.value.historyManagement.selectedIds.size)
        repo.fail = false; repo.gate = CompletableDeferred()
        model.deleteHistory(); runCurrent()
        model.deleteHistory(); model.navigate(Screen.LIBRARY); model.back(); model.cancelHistoryDelete(); runCurrent()
        assertEquals(2, repo.calls)
        assertTrue(model.state.value.busy)
        assertEquals(3, model.state.value.history.size)
        assertEquals(Screen.HISTORY, model.state.value.screen)
        assertEquals(3, model.state.value.historyManagement.pending.size)
        repo.gate!!.complete(Unit); runCurrent()
        assertTrue(model.state.value.history.isEmpty())
        assertFalse(model.state.value.busy)
        assertFalse(model.state.value.historyManagement.managing)
        assertEquals("已删除 3 条练习记录。", model.state.value.historyManagement.notice)
        assertEquals(drafts, model.state.value.drafts)
    }

    @Test fun persistenceResultDoesNotOptimisticallyRewriteHistory() = exercise { repo, model ->
        model.requestHistoryDelete("1")
        repo.publish = false
        model.deleteHistory(); runCurrent()
        assertEquals(3, model.state.value.history.size)
        assertEquals(setOf("1"), repo.deleted)
        repo.history.value = repo.history.value.filterNot { it.id in repo.deleted }; runCurrent()
        assertEquals(listOf("2", "3"), model.state.value.history.map { it.id })
    }

    @Test fun selectAllDoesNotGrowAndLeavingClearsTransientState() = exercise { repo, model ->
        model.manageHistory(); model.toggleAllHistory()
        repo.history.value += repo.row("4"); runCurrent()
        assertEquals(setOf("passage:1", "passage:2", "passage:3"), model.state.value.historyManagement.selectedIds)
        repo.history.value = repo.history.value.filterNot { it.id == "2" }; runCurrent()
        assertEquals(setOf("passage:1", "passage:3"), model.state.value.historyManagement.selectedIds)
        model.navigate(Screen.SETTINGS); runCurrent()
        assertEquals(HistoryManagementState(), model.state.value.historyManagement)
        model.navigate(Screen.HISTORY); runCurrent()
        model.requestHistoryDelete("missing"); model.deleteHistory(); runCurrent()
        assertEquals(0, repo.calls)
    }
}
