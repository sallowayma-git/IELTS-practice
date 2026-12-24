package org.ielts.evo.android

import androidx.lifecycle.ViewModelStore
import androidx.lifecycle.ViewModelProvider
import androidx.test.core.app.ApplicationProvider
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.async
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.test.*
import org.ielts.evo.android.data.*
import org.ielts.evo.android.domain.*
import org.ielts.evo.android.ui.*
import org.junit.Assert.*
import org.junit.Test

@OptIn(ExperimentalCoroutinesApi::class)
class EvoViewModelPersistenceTest {
    @Test fun failedSaveRetainsInputAndBlocksLeavingUntilRetryCommits() = runTest {
        Dispatchers.setMain(StandardTestDispatcher(testScheduler))
        val store = ViewModelStore()
        try {
            val app = ApplicationProvider.getApplicationContext<EvoApplication>()
            val asset = app.repository.assets().first()
            val original = Draft("failure-test", asset.id, "2026-12-19T00:00:00Z")
            val repo = object : ReadingRepository {
                var fail = true
                var persisted = original
                override val drafts = MutableStateFlow(emptyList<DraftSummary>())
                override val history = MutableStateFlow(emptyList<AttemptSummary>())
                override suspend fun assets() = listOf(asset)
                override suspend fun openDraft(assetId: String) = PracticeSession(asset, persisted)
                override suspend fun saveDraft(draft: Draft) { if (fail) error("Simulated disk write failure"); persisted = draft }
                override suspend fun submit(draft: Draft): Attempt = error("Not part of this test")
                override suspend fun attempt(id: String): Attempt = error("Not part of this test")
                override suspend fun deleteAttempts(ids: Set<String>): Int = error("Not part of this test")
            }
            val model = ViewModelProvider(store, EvoViewModel.Factory(repo, app.preferences))[EvoViewModel::class.java]
            runCurrent()
            model.open(asset.id)
            runCurrent()
            model.answer("q1", "viii")
            model.mark("q1")
            runCurrent()
            assertEquals(listOf("viii"), model.state.value.session!!.draft.answers["q1"])
            assertTrue("q1" in model.state.value.session!!.draft.marked)
            assertNotNull(model.state.value.saveError)
            assertEquals(0L, model.state.value.savedRevision)
            model.navigate(Screen.LIBRARY)
            runCurrent()
            assertEquals(Screen.PRACTICE, model.state.value.screen)
            repo.fail = false
            model.retrySave()
            runCurrent()
            assertNull(model.state.value.saveError)
            assertEquals(repo.persisted.revision, model.state.value.savedRevision)
            assertEquals(listOf("viii"), repo.persisted.answers["q1"])
            model.navigate(Screen.LIBRARY)
            runCurrent()
            assertEquals(Screen.LIBRARY, model.state.value.screen)
            // A restore is only available after navigation has flushed queued
            // edits. Its explicit barrier drains the same production save queue.
            model.open(asset.id); runCurrent()
            model.answer("q1", "latest-before-restore")
            model.mark("q1")
            model.navigate(Screen.SETTINGS); runCurrent()
            val barrier = async { model.prepareRestore() }
            runCurrent(); barrier.await()
            assertEquals(listOf("latest-before-restore"), repo.persisted.answers["q1"])
            val drained = repo.persisted
            model.restored()
            model.foreground(true)
            model.answer("q1", "obsolete-session")
            advanceTimeBy(10_001); runCurrent()
            assertNull(model.state.value.session)
            assertEquals(drained, repo.persisted)
        } finally { store.clear(); runCurrent(); Dispatchers.resetMain() }
    }
}
