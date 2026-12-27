package org.ielts.evo.android

import androidx.lifecycle.ViewModelStore
import androidx.test.core.app.ApplicationProvider
import kotlinx.coroutines.*
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.test.*
import org.ielts.evo.android.data.*
import org.ielts.evo.android.domain.*
import org.ielts.evo.android.ui.*
import org.junit.Assert.*
import org.junit.Test

@OptIn(ExperimentalCoroutinesApi::class)
class ReadingSetViewModelTest {
    private class Sets(val snapshot: ReadingSetSnapshot) : ReadingSetRepository {
        override val drafts = MutableStateFlow(emptyList<SetDraftEntity>())
        var value = SetDraft("model-set", snapshot.definition.id, "2026-12-27T00:00:00Z",
            snapshot.assets.associate { it.id to SetPassageState(currentQuestionId = "q1") }, snapshot.assets.first().id)
        var failSave = false
        var failSubmit = false
        var saves = 0
        var result: SetAttempt? = null
        override suspend fun sets() = listOf(snapshot)
        override suspend fun openDraft(setId: String) = SetPracticeSession(snapshot, value)
        override suspend fun saveDraft(draft: SetDraft) { saves++; if (failSave) error("injected"); value = draft }
        override suspend fun submit(draft: SetDraft): SetAttempt {
            if (failSubmit) error("injected")
            return result ?: ReadingSetScorer.score(snapshot, draft, draft.startedAt).also { result = it }
        }
        override suspend fun attempt(id: String) = requireNotNull(result)
    }
    private fun exercise(test: suspend TestScope.(EvoViewModel, Sets, (Long) -> Unit) -> Unit) = runTest {
        Dispatchers.setMain(StandardTestDispatcher(testScheduler))
        val store = ViewModelStore()
        try {
            val app = ApplicationProvider.getApplicationContext<EvoApplication>()
            val snapshot = sixTableFixture().setDrafts.single().let { EvoJson.decodeFromString<ReadingSetSnapshot>(it.snapshotJson) }
            val sets = Sets(snapshot)
            var now = 1000L
            val model = EvoViewModel(app.repository, app.preferences, { now }, sets)
            store.put("sets", model)
            runCurrent(); model.foreground(true); model.openSet(snapshot.definition.id); runCurrent()
            test(model, sets) { now += it }
        } finally { store.clear(); runCurrent(); Dispatchers.resetMain() }
    }

    @Test fun crossPassageStateAndSharedClockSurvivePauseBackgroundAndResume() = exercise { model, repo, elapse ->
        val ids = repo.snapshot.definition.assetIds
        elapse(2000); model.answer("q1", "first"); model.mark("q1"); model.scroll("passage", 2, 24, ids[0]); runCurrent()
        model.switchPassage(ids[1]); runCurrent()
        elapse(3000); model.answer("q1", "second"); model.scroll("questions", 3, 17, ids[1]); runCurrent()
        model.scroll("passage", 0, 0, ids[0]); runCurrent()
        model.togglePause(); elapse(9000); model.foreground(false); runCurrent()
        assertEquals(5000L, repo.value.durationMs)
        model.foreground(true); model.togglePause(); elapse(1000); model.foreground(false); runCurrent()
        elapse(8000); model.foreground(true)
        model.switchPassage(ids[0], "q2"); runCurrent()
        val current = model.state.value.session!!.draft
        assertEquals(listOf("first"), current.answers["q1"])
        assertEquals(setOf("q1"), current.marked)
        assertEquals(2, current.passageIndex); assertEquals(24, current.passageOffset)
        assertEquals("q2", current.currentQuestionId)
        assertEquals(6000L, current.durationMs)
        assertEquals(listOf("second"), repo.value.passages.getValue(ids[1]).answers["q1"])
        assertEquals(3, repo.value.passages.getValue(ids[1]).questionIndex)
    }

    @Test fun failedSaveBlocksSwitchExitAndSubmissionUntilRetryWithoutLosingInput() = exercise { model, repo, _ ->
        repo.failSave = true
        model.answer("q1", "retained"); runCurrent()
        assertNotNull(model.state.value.saveError)
        model.switchPassage(repo.snapshot.assets[1].id); runCurrent()
        assertEquals(repo.snapshot.assets[0].id, model.state.value.session!!.asset.id)
        model.navigate(Screen.LIBRARY); runCurrent(); assertEquals(Screen.PRACTICE, model.state.value.screen)
        model.submit(); runCurrent(); assertNull(repo.result)
        assertEquals(listOf("retained"), model.state.value.session!!.draft.answers["q1"])
        repo.failSave = false; model.retrySave(); runCurrent(); assertNull(model.state.value.saveError)
        repo.failSubmit = true; model.submit(); runCurrent(); assertNotNull(model.state.value.error)
        repo.failSubmit = false; model.submit(); model.submit(); runCurrent()
        assertEquals(Screen.REVIEW, model.state.value.screen)
        assertEquals(listOf("retained"), repo.result!!.draft.passages.getValue(repo.snapshot.assets[0].id).answers["q1"])
        assertNull(model.state.value.setSession)
    }

    @Test fun restoreBarrierDrainsSetWritesAndInvalidatesActiveProjections() = exercise { model, repo, _ ->
        model.answer("q1", "saved"); model.navigate(Screen.SETTINGS); runCurrent()
        model.prepareRestore()
        assertEquals(listOf("saved"), repo.value.passages.getValue(repo.snapshot.assets.first().id).answers["q1"])
        model.restored()
        assertNull(model.state.value.session); assertNull(model.state.value.setSession); assertNull(model.state.value.setReview)
        val count = repo.saves
        model.retrySave(); runCurrent(); assertEquals(count, repo.saves)
    }
}
