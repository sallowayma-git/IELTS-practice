package org.ielts.evo.android

import androidx.lifecycle.SavedStateHandle
import androidx.lifecycle.ViewModelStore
import java.io.File
import kotlinx.coroutines.*
import kotlinx.coroutines.test.*
import org.ielts.evo.android.data.*
import org.ielts.evo.android.domain.*
import org.ielts.evo.android.ui.*
import org.junit.Assert.*
import org.junit.Test

@OptIn(ExperimentalCoroutinesApi::class)
class RestoreViewModelTest {
    private class Repository : BackupRestoreRepository {
        var current = BackupSnapshot(emptyList(), emptyList(), emptyList(), emptyList()).localState()
        var replacements = 0; var fail = false; var gate: CompletableDeferred<Unit>? = null
        override suspend fun current() = current
        override suspend fun replace(snapshot: BackupSnapshot, expected: String): LocalRestoreState {
            if (current.fingerprint != expected) throw StaleRestorePreview(current)
            replacements++; gate?.await(); if (fail) error("write failed")
            current = snapshot.localState(); return current
        }
    }
    private class Importer : BackupImporter {
        var preparations = 0; var discards = 0; var fail = false; var verifyFails = false
        var cancelledReadCleanup: CompletableDeferred<Unit>? = null
        override suspend fun initialize() {}
        override suspend fun prepare(source: String): PreparedRestore {
            preparations++; if (fail) throw BackupImportException("Invalid backup")
            cancelledReadCleanup?.let { cleanup ->
                try { awaitCancellation() } finally { withContext(NonCancellable) { cleanup.await() } }
            }
            return PreparedRestore("prepared", File("unused"), BackupManifest(exportedAt = "time", applicationId = "app",
                versionName = "beta.3", versionCode = 4, counts = backupFixture().counts(), payloadSha256 = "hash"), "archive", backupFixture())
        }
        override suspend fun verify(backup: PreparedRestore) { if (verifyFails) error("Changed staging") }
        override suspend fun discard(backup: PreparedRestore) { discards++ }
    }
    private class Journal : RestoreJournal {
        var record: RestoreOperationRecord? = null; var failClear = false
        override suspend fun read() = record
        override suspend fun begin(record: RestoreOperationRecord) { this.record = record }
        override suspend fun clear() { if (failClear) error("cleanup"); record = null }
    }
    private fun exercise(test: suspend TestScope.(RestoreViewModel, Repository, Importer, Journal, LearningDataCoordinator, ViewModelStore) -> Unit) = runTest {
        Dispatchers.setMain(StandardTestDispatcher(testScheduler))
        val repository = Repository(); val importer = Importer(); val journal = Journal(); val operations = LearningDataCoordinator()
        val store = ViewModelStore()
        val model = RestoreViewModel(repository, importer, journal, operations, SavedStateHandle(), snapshotDispatcher = StandardTestDispatcher(testScheduler))
        store.put("restore", model)
        try { runCurrent(); test(model, repository, importer, journal, operations, store) }
        finally { store.clear(); runCurrent(); Dispatchers.resetMain() }
    }
    private fun select(model: RestoreViewModel) {
        model.start(); assertTrue(model.claimPicker(model.state.value.requestId!!)); model.selected("source")
    }
    @Test fun previewAndCancelledConfirmationNeverWriteAndBlockExport() = exercise { model, repo, importer, _, operations, _ ->
        select(model); runCurrent()
        assertEquals(RestorePhase.PREVIEW, model.state.value.phase)
        assertEquals(0, repo.replacements); assertFalse(operations.claim("export"))
        model.requestConfirmation(); model.dismissConfirmation()
        assertEquals(RestorePhase.PREVIEW, model.state.value.phase)
        model.cancel(); runCurrent()
        assertEquals(0, repo.replacements); assertEquals(1, importer.discards); assertTrue(operations.claim("export"))
        operations.release("export")
    }
    @Test fun duplicatePickerAndRestoreActionsCommitOnceOnlyAfterCompletion() = exercise { model, repo, importer, _, _, store ->
        select(model); model.selected("duplicate"); runCurrent()
        assertEquals(1, importer.preparations)
        repo.gate = CompletableDeferred()
        model.requestConfirmation(); model.restore(); model.restore()
        runCurrent()
        assertEquals(RestorePhase.RESTORING, model.state.value.phase)
        store.clear(); runCurrent()
        assertEquals(RestorePhase.RESTORING, model.state.value.phase)
        repo.gate!!.complete(Unit)
        advanceUntilIdle()
        assertEquals(RestorePhase.SUCCESS, model.state.value.phase); assertEquals(1, repo.replacements)
        assertEquals(backupFixture().localState(), repo.current)
    }
    @Test fun staleLocalDataRefreshesPreviewAndRequiresAnotherConfirmation() = exercise { model, repo, _, _, _, _ ->
        select(model); runCurrent()
        repo.current = backupFixture().copy(attempts = emptyList()).localState()
        model.requestConfirmation(); model.restore()
        advanceUntilIdle()
        assertEquals(RestorePhase.PREVIEW, model.state.value.phase)
        assertEquals(repo.current, model.state.value.preview!!.local)
        assertEquals(0, repo.replacements)
        model.restore(); runCurrent()
        assertEquals(0, repo.replacements)
        model.requestConfirmation(); model.restore(); advanceUntilIdle()
        assertEquals(1, repo.replacements)
        assertEquals(RestorePhase.SUCCESS, model.state.value.phase)
    }
    @Test fun failedImportAndChangedStagingPreserveDataAndPermitRetry() = exercise { model, repo, importer, _, _, _ ->
        val before = repo.current
        importer.fail = true; select(model); runCurrent()
        assertEquals(RestorePhase.FAILED, model.state.value.phase); assertEquals(before, repo.current)
        importer.fail = false; select(model); runCurrent()
        importer.verifyFails = true; model.requestConfirmation(); model.restore(); runCurrent()
        assertEquals(RestorePhase.FAILED, model.state.value.phase); assertEquals(0, repo.replacements)
        assertEquals(before, repo.current)
    }
    @Test fun recoveryClassifiesCommittedAndRolledBackOperationsWithoutReplay() = exercise { _, repo, importer, journal, operations, store ->
        for (committed in listOf(false, true)) {
            val before = BackupSnapshot(emptyList(), emptyList(), emptyList(), emptyList()).localState()
            val after = backupFixture().localState()
            repo.current = if (committed) after else before
            journal.record = RestoreOperationRecord("interrupted", before.fingerprint, after.fingerprint, fingerprintVersion = 6)
            val restarted = RestoreViewModel(repo, importer, journal, operations, SavedStateHandle(mapOf("restorePending" to true)))
            store.put("restart-$committed", restarted); runCurrent()
            assertTrue(restarted.state.value.message!!.contains(if (committed) "完整一致" else "未提交"))
            assertEquals(0, repo.replacements); assertEquals(0, importer.preparations); assertNull(journal.record)
        }
    }
    @Test fun cleanupFailureAfterCommitStillReportsSuccessfulRestoration() = exercise { model, repo, _, journal, _, _ ->
        select(model); runCurrent(); journal.failClear = true
        model.requestConfirmation(); model.restore()
        advanceUntilIdle()
        assertEquals(RestorePhase.SUCCESS, model.state.value.phase)
        assertTrue(model.state.value.message!!.contains("标记")); assertEquals(backupFixture().localState(), repo.current)
    }

    @Test fun legacyJournalIsClassifiedUsingOriginalFourTableFingerprint() = exercise { _, repo, importer, journal, operations, store ->
        val before = BackupSnapshot(emptyList(), emptyList(), emptyList(), emptyList()).localState()
        val after = backupFixture().backfillMistakes().localState()
        for (committed in listOf(false, true)) {
            repo.current = if (committed) after else before
            journal.record = RestoreOperationRecord("legacy", requireNotNull(before.legacyFingerprint), after.legacyFingerprint)
            val restarted = RestoreViewModel(repo, importer, journal, operations, SavedStateHandle())
            store.put("legacy-$committed", restarted); runCurrent()
            assertTrue(restarted.state.value.message!!.contains(if (committed) "完整一致" else "未提交"))
        }
        repo.current = sixTableFixture().localState()
        journal.record = RestoreOperationRecord("legacy-with-new-data", requireNotNull(before.legacyFingerprint), after.legacyFingerprint)
        val restarted = RestoreViewModel(repo, importer, journal, operations, SavedStateHandle())
        store.put("legacy-new-data", restarted); runCurrent()
        assertFalse(restarted.state.value.message!!.contains("完整一致"))
        assertEquals(0, repo.replacements)
    }
    @Test fun versionTwoJournalRequiresUnchangedDeterministicMistakes() = exercise { _, repo, importer, journal, operations, store ->
        val before = BackupSnapshot(emptyList(), emptyList(), emptyList(), emptyList()).localState()
        val normalized = sixTableFixture().backfillMistakes()
        for (changed in listOf(false, true)) {
            val current = if (changed) normalized.copy(reviewDrafts = tenTableFixture().reviewDrafts) else normalized
            repo.current = current.localState()
            journal.record = RestoreOperationRecord("v2-$changed", requireNotNull(before.version2Fingerprint),
                normalized.version2Fingerprint(), fingerprintVersion = 2)
            val restarted = RestoreViewModel(repo, importer, journal, operations, SavedStateHandle())
            store.put("v2-$changed", restarted); runCurrent()
            assertEquals(!changed, restarted.state.value.message!!.contains("完整一致"))
        }
        for (changed in listOf(false, true)) {
            val original = tenTableFixture()
            repo.current = (if (changed) elevenTableFixture() else original).localState()
            journal.record = RestoreOperationRecord("v3-$changed", requireNotNull(before.version3Fingerprint),
                original.version3Fingerprint(), fingerprintVersion = 3)
            val restarted = RestoreViewModel(repo, importer, journal, operations, SavedStateHandle())
            store.put("v3-$changed", restarted); runCurrent()
            assertEquals(!changed, restarted.state.value.message!!.contains("完整一致"))
        }
        for (changed in listOf(false, true)) {
            val original = elevenTableFixture()
            repo.current = (if (changed) thirteenTableFixture() else original).localState()
            journal.record = RestoreOperationRecord("v4-$changed", requireNotNull(before.version4Fingerprint),
                original.version4Fingerprint(), fingerprintVersion = 4)
            val restarted = RestoreViewModel(repo, importer, journal, operations, SavedStateHandle())
            store.put("v4-$changed", restarted); runCurrent()
            assertEquals(!changed, restarted.state.value.message!!.contains("完整一致"))
        }
        for (changed in listOf(false, true)) {
            val original = thirteenTableFixture()
            repo.current = (if (changed) fourteenTableFixture() else original).localState()
            journal.record = RestoreOperationRecord("v5-$changed", requireNotNull(before.version5Fingerprint),
                original.version5Fingerprint(), fingerprintVersion = 5)
            val restarted = RestoreViewModel(repo, importer, journal, operations, SavedStateHandle())
            store.put("v5-$changed", restarted); runCurrent()
            assertEquals(!changed, restarted.state.value.message!!.contains("完整一致"))
        }
        assertEquals(0, repo.replacements)
    }
    @Test fun disposedOwnersRetainExclusivityUntilCancelledReadCleanupCompletes() = exercise { model, repo, importer, journal, operations, store ->
        val cleanup = CompletableDeferred<Unit>()
        importer.cancelledReadCleanup = cleanup
        val otherStore = ViewModelStore()
        try {
            select(model); runCurrent()
            assertEquals(RestorePhase.READING, model.state.value.phase)
            val blocked = RestoreViewModel(repo, importer, journal, operations, SavedStateHandle())
            otherStore.put("blocked", blocked)
            assertEquals(RestorePhase.FAILED, blocked.state.value.phase)
            otherStore.clear(); runCurrent()
            assertFalse("A non-owner cannot release the active read", operations.claim("export"))
            store.clear(); runCurrent()
            assertFalse("Cancelled read cleanup still owns staging and journal", operations.claim("export"))
            assertNotNull(journal.record)
            cleanup.complete(Unit); runCurrent()
            assertNull(journal.record)
            assertTrue(operations.claim("export")); operations.release("export")
            assertEquals(0, repo.replacements)
        } finally { cleanup.complete(Unit); otherStore.clear() }
    }
}
