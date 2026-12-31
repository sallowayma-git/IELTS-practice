package org.ielts.evo.android

import androidx.lifecycle.ViewModel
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
class EvoViewModelClockTest {
    @Test fun paneChangeResumesAfterForegroundReturnsDuringSave() = transitionScenario()

    @Test fun questionJumpResumesAfterForegroundReturnsDuringSave() = transitionScenario(jump = true)

    @Test fun failedTransitionSaveStillResumesTheClock() = transitionScenario(failSave = true)

    @Test fun manualPauseSurvivesTheInterruptedTransition() = transitionScenario(manuallyPaused = true)

    @Test fun transitionFinishingInBackgroundWaitsForForeground() = transitionScenario(returnBeforeSave = false)

    private fun transitionScenario(
        jump: Boolean = false,
        failSave: Boolean = false,
        manuallyPaused: Boolean = false,
        returnBeforeSave: Boolean = true,
    ) = runTest {
        for (covered in listOf(false, true)) withModel { model, repo ->
            advanceTimeBy(2_000); runCurrent()
            if (manuallyPaused) { model.togglePause(); runCurrent() }
            val gate = CompletableDeferred<Unit>()
            repo.nextSave = gate
            repo.failBlockedSave = failSave
            val target = repo.asset.questions.last().id
            if (jump) model.jump(target) else model.pane("questions")
            runCurrent()
            assertTrue(model.state.value.busy)

            model.foreground(false)
            advanceTimeBy(10_000); runCurrent()
            assertEquals(2_000L, model.state.value.elapsedMs)
            if (returnBeforeSave) model.foreground(true)
            advanceTimeBy(1_000); runCurrent()
            assertTrue(model.state.value.busy)
            if (covered) model.obscured(true)
            gate.complete(Unit)
            runCurrent()
            assertFalse(model.state.value.busy)
            if (failSave) {
                assertNotNull(model.state.value.saveError)
                assertEquals("passage", model.state.value.session!!.draft.pane)
            } else {
                assertEquals("questions", model.state.value.session!!.draft.pane)
                if (jump) {
                    assertEquals(target, model.state.value.session!!.draft.currentQuestionId)
                    assertTrue(model.state.value.jumpSerial > 0)
                }
            }

            if (covered) {
                advanceTimeBy(2_000); runCurrent()
                assertEquals(2_000L, model.state.value.elapsedMs)
                model.togglePause(); model.togglePause(); runCurrent()
                advanceTimeBy(2_000); runCurrent()
                assertEquals(2_000L, model.state.value.elapsedMs)
                model.obscured(false)
            }
            advanceTimeBy(2_000); runCurrent()
            if (manuallyPaused || !returnBeforeSave) {
                assertEquals(2_000L, model.state.value.elapsedMs)
                if (manuallyPaused) {
                    assertTrue(model.state.value.session!!.draft.manuallyPaused)
                    model.togglePause()
                } else model.foreground(true)
                advanceTimeBy(2_000); runCurrent()
            }
            assertEquals(4_000L, model.state.value.elapsedMs)
            model.answer(repo.asset.questions.first().id, "answer")
            runCurrent()
            assertEquals(4_000L, repo.persisted.durationMs)
            model.submit()
            runCurrent()
            assertEquals(Screen.REVIEW, model.state.value.screen)
            assertEquals(4_000L, model.state.value.review!!.draft.durationMs)
        }
    }

    @Test fun leavingAndSubmittingStayStoppedWhileTheirSaveIsPending() = runTest {
        for (submit in listOf(false, true)) withModel { model, repo ->
            advanceTimeBy(2_000); runCurrent()
            val gate = CompletableDeferred<Unit>()
            repo.nextSave = gate
            if (submit) model.submit() else model.navigate(Screen.LIBRARY)
            runCurrent()
            assertTrue(model.state.value.busy)
            model.foreground(false)
            advanceTimeBy(10_000); runCurrent()
            model.foreground(true)
            advanceTimeBy(2_000); runCurrent()
            assertEquals(2_000L, model.state.value.elapsedMs)
            gate.complete(Unit)
            runCurrent()
            assertEquals(if (submit) Screen.REVIEW else Screen.LIBRARY, model.state.value.screen)
            assertEquals(2_000L, repo.persisted.durationMs)
            if (submit) assertEquals(2_000L, model.state.value.review!!.draft.durationMs)
        }
    }

    private suspend fun TestScope.withModel(block: suspend TestScope.(EvoViewModel, SlowRepository) -> Unit) {
        Dispatchers.setMain(StandardTestDispatcher(testScheduler))
        val store = ViewModelStore()
        try {
            val app = ApplicationProvider.getApplicationContext<EvoApplication>()
            val repo = SlowRepository(app.repository.assets().first())
            val model = ViewModelProvider(store, object : ViewModelProvider.Factory {
                @Suppress("UNCHECKED_CAST")
                override fun <T : ViewModel> create(modelClass: Class<T>): T =
                    EvoViewModel(repo, app.preferences, nowMs = { testScheduler.currentTime }) as T
            })[EvoViewModel::class.java]
            runCurrent()
            model.foreground(true)
            model.open(repo.asset.id)
            runCurrent()
            block(model, repo)
        } finally {
            store.clear()
            runCurrent()
            Dispatchers.resetMain()
        }
    }

    private class SlowRepository(val asset: ReadingAsset) : ReadingRepository {
        var persisted = Draft("clock-test", asset.id, "2026-12-19T00:00:00Z")
        var nextSave: CompletableDeferred<Unit>? = null
        var failBlockedSave = false
        override val drafts = MutableStateFlow(emptyList<DraftSummary>())
        override val history = MutableStateFlow(emptyList<AttemptSummary>())
        override suspend fun assets() = listOf(asset)
        override suspend fun openDraft(assetId: String) = PracticeSession(asset, persisted)
        override suspend fun saveDraft(draft: Draft) {
            val gate = nextSave
            nextSave = null
            if (gate != null) {
                gate.await()
                if (failBlockedSave) error("Simulated delayed write failure")
            }
            persisted = draft
        }
        override suspend fun submit(draft: Draft) = Attempt(
            draft.id, draft, "2026-12-19T00:01:00Z", asset, ReadingScorer.score(asset, draft.answers),
        )
        override suspend fun attempt(id: String): Attempt = error("Not part of this test")
        override suspend fun deleteAttempts(ids: Set<String>): Int = error("Not part of this test")
    }
}
