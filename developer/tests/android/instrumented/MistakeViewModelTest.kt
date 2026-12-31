package org.ielts.evo.android

import androidx.lifecycle.ViewModelStore
import kotlinx.coroutines.*
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.test.*
import org.ielts.evo.android.data.*
import org.ielts.evo.android.domain.*
import org.ielts.evo.android.ui.*
import org.junit.Assert.*
import org.junit.Test

@OptIn(ExperimentalCoroutinesApi::class)
class MistakeViewModelTest {
    private class Repo : MistakeReviewRepository {
        val collected = collectMistakes("set", sixTableFixture().setAttempts.single().attemptJson)
        val entry = collected.entries.first()
        override val mistakes = MutableStateFlow(listOf(MistakeSummary(entry, collected.source, 0, null, false)))
        var draft: MistakeReviewDraft? = null
        var results = emptyList<MistakeReviewAttempt>()
        var failSave = false; var failSubmit = false; var failDelete = false
        var writes = 0
        override suspend fun detail(id: String) = MistakeDetail(entry, collected.source, draft, results, true)
        override suspend fun openDraft(id: String): MistakeDetail {
            if (draft == null) {
                val key = "retry-${results.size}"
                draft = MistakeReviewDraft(key, id, Draft(key, entry.assetId, "2026-12-28T00:00:00Z",
                    currentQuestionId = entry.group(collected.source).questions.first().id, pane = "questions"))
            }
            return detail(id)
        }
        override suspend fun saveDraft(draft: MistakeReviewDraft) { if (failSave) error("injected"); writes++; this.draft = draft }
        override suspend fun submit(draft: MistakeReviewDraft): MistakeReviewAttempt {
            if (failSubmit) error("injected")
            val result = MistakeReviewAttempt(draft.id, entry.id, results.size + 1L, draft.practice.startedAt, draft,
                ReadingScorer.score(entry.practiceAsset(collected.source), draft.practice.answers))
            results = listOf(result) + results; this.draft = null
            return result
        }
        override suspend fun delete(id: String) { if (failDelete) error("injected"); draft = null; results = emptyList(); mistakes.value = emptyList() }
    }
    private fun exercise(block: suspend TestScope.(MistakeReviewViewModel, Repo, LearningDataCoordinator, (Long) -> Unit) -> Unit) = runTest {
        Dispatchers.setMain(StandardTestDispatcher(testScheduler))
        val store = ViewModelStore()
        try {
            val repo = Repo(); val operations = LearningDataCoordinator(); var now = 0L
            val model = MistakeReviewViewModel(repo, operations) { now }
            store.put("model", model); runCurrent()
            model.visible(true); model.foreground(true); model.open(repo.entry.id); runCurrent(); model.beginRetry(); runCurrent()
            block(model, repo, operations) { now += it }
        } finally { store.clear(); runCurrent(); Dispatchers.resetMain() }
    }

    @Test fun clockExcludesBackgroundPauseAndTimeAwayAndKeepsPositions() = exercise { model, repo, _, elapse ->
        elapse(2000); model.answer(repo.entry.group(repo.collected.source).questions.first().id, "retained")
        model.scroll("passage", 2, 15); model.scroll("questions", 1, 9); runCurrent()
        model.pane("passage"); runCurrent()
        model.focusQuestion(repo.draft!!.practice.currentQuestionId); runCurrent()
        assertEquals("questions", repo.draft!!.practice.pane)
        model.pause(); elapse(8000); model.foreground(false); runCurrent()
        assertEquals(2000L, repo.draft!!.practice.durationMs)
        model.obscured(true); model.foreground(true); model.pause(); elapse(9000); model.retrySave(); runCurrent()
        assertEquals(2000L, repo.draft!!.practice.durationMs)
        model.obscured(false); elapse(3000); model.back {}; runCurrent()
        assertEquals(5000L, repo.draft!!.practice.durationMs)
        assertEquals(15, repo.draft!!.practice.passageOffset); assertEquals(9, repo.draft!!.practice.questionOffset)
        elapse(10000); model.beginRetry(); runCurrent(); elapse(1000); model.foreground(false); runCurrent()
        assertEquals(6000L, repo.draft!!.practice.durationMs)
    }

    @Test fun failedSaveRetainsInputAndPreventsLeavingUntilRetrySucceeds() = exercise { model, repo, _, _ ->
        val question = repo.entry.group(repo.collected.source).questions.first().id
        repo.failSave = true; model.answer(question, "unsaved"); runCurrent()
        var left = false; model.leave { left = true }; runCurrent()
        assertFalse(left); assertNotNull(model.state.value.saveError)
        assertEquals(listOf("unsaved"), model.state.value.draft!!.practice.answers[question])
        repo.failSave = false; model.retrySave(); runCurrent(); model.leave { left = true }; runCurrent()
        assertTrue(left); assertEquals(listOf("unsaved"), repo.draft!!.practice.answers[question])
    }

    @Test fun failedSubmissionRetainsDraftAndRepeatedReviewsHaveSeparateResults() = exercise { model, repo, _, elapse ->
        model.obscured(true); repo.failSubmit = true; model.requestSubmit(); model.submit(); runCurrent()
        assertEquals(MistakeScreen.RETRY, model.state.value.screen); assertNotNull(repo.draft)
        assertTrue(repo.results.isEmpty())
        elapse(9000); model.retrySave(); runCurrent(); assertEquals(0L, repo.draft!!.practice.durationMs)
        model.obscured(false)
        repo.failSubmit = false; model.dismissError(); model.submit(); runCurrent()
        assertEquals(MistakeScreen.RESULT, model.state.value.screen)
        model.beginRetry(); runCurrent(); model.submit(); runCurrent()
        assertEquals(listOf(2L, 1L), repo.results.map { it.sequence })
    }

    @Test fun failedDeletionKeepsConfirmationAndCommittedState() = exercise { model, repo, _, _ ->
        model.back {}; runCurrent(); repo.failDelete = true; model.requestDelete(); model.delete(); runCurrent()
        assertTrue(model.state.value.deleting); assertTrue(repo.mistakes.value.isNotEmpty())
        repo.failDelete = false; model.dismissError(); model.delete(); runCurrent()
        assertEquals(MistakeScreen.LIST, model.state.value.screen); assertFalse(model.state.value.deleting)
    }

    @Test fun restorationInvalidatesOldUiAndQueuedSaves() = exercise { model, repo, operations, _ ->
        val question = repo.entry.group(repo.collected.source).questions.first().id
        model.answer(question, "queued")
        val writes = repo.writes
        operations.replace { Unit }; runCurrent()
        assertEquals(MistakeScreen.LIST, model.state.value.screen); assertNull(model.state.value.draft)
        assertEquals(writes, repo.writes)
    }
}
