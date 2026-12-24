package org.ielts.evo.android

import androidx.lifecycle.SavedStateHandle
import androidx.lifecycle.ViewModelProvider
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
class BackupViewModelTest {
    private class Exporter : BackupExporter {
        var preparations = 0; var saves = 0; var discarded = 0
        var fail = false
        var gate: CompletableDeferred<Unit>? = null
        var discardGate: CompletableDeferred<Unit>? = null
        override suspend fun prepare(snapshot: BackupSnapshotV1): PreparedBackup {
            preparations++
            return PreparedBackup("id-$preparations", "backup.zip", File("unused"), BackupManifestV1(exportedAt = "time",
                applicationId = "app", versionName = "test", versionCode = 4, counts = snapshot.counts(), payloadSha256 = "hash"), "hash", 1)
        }
        override suspend fun save(backup: PreparedBackup, destination: String) {
            saves++; gate?.await(); if (fail) error("Failure")
        }
        override suspend fun discard(backup: PreparedBackup) { discarded++; discardGate?.await() }
    }
    private fun exercise(test: suspend TestScope.(BackupViewModel, Exporter, SavedStateHandle, ViewModelStore, LearningDataCoordinator) -> Unit) = runTest {
        Dispatchers.setMain(StandardTestDispatcher(testScheduler))
        val exporter = Exporter(); val saved = SavedStateHandle(); val store = ViewModelStore()
        val operations = LearningDataCoordinator()
        val factory = object : ViewModelProvider.Factory {
            @Suppress("UNCHECKED_CAST")
            override fun <T : androidx.lifecycle.ViewModel> create(modelClass: Class<T>): T =
                BackupViewModel(BackupRepository { backupFixture() }, exporter, saved, operations) as T
        }
        try { val model = ViewModelProvider(store, factory)[BackupViewModel::class.java]; runCurrent(); test(model, exporter, saved, store, operations) }
        finally { store.clear(); runCurrent(); Dispatchers.resetMain() }
    }

    @Test fun duplicatePreparationAndPickerClaimsAreIgnoredAndCancelCleansUp() = exercise { model, exporter, saved, _, _ ->
        model.start(); model.start(); runCurrent()
        assertEquals(1, exporter.preparations)
        assertTrue(model.claimPicker("id-1")); assertFalse(model.claimPicker("id-1"))
        model.selected(null); model.selected("duplicate"); runCurrent()
        assertEquals(0, exporter.saves); assertEquals(1, exporter.discarded)
        assertEquals(BackupPhase.IDLE, model.state.value.phase); assertEquals(false, saved.get<Boolean>("backupPending"))
    }

    @Test fun failedWriteRetriesWithNewSnapshotAndWaitsForVerification() = exercise { model, exporter, _, _, _ ->
        exporter.fail = true
        model.start(); runCurrent(); model.claimPicker("id-1"); model.selected("target"); runCurrent()
        assertEquals(BackupPhase.FAILED, model.state.value.phase); assertEquals(1, exporter.discarded)
        exporter.fail = false; exporter.gate = CompletableDeferred()
        model.start(); runCurrent(); model.claimPicker("id-2"); model.selected("retry"); runCurrent()
        assertEquals(BackupPhase.WRITING, model.state.value.phase)
        model.start(); model.selected("duplicate"); runCurrent(); assertEquals(2, exporter.preparations)
        exporter.gate!!.complete(Unit); runCurrent()
        assertEquals(BackupPhase.SUCCESS, model.state.value.phase); assertEquals(2, exporter.saves); assertEquals(2, exporter.discarded)
    }

    @Test fun recreatedProcessReportsInterruptionWithoutRewritingDestination() = exercise { _, exporter, _, store, _ ->
        val restored = BackupViewModel(BackupRepository { backupFixture() }, exporter, SavedStateHandle(mapOf("backupPending" to true)))
        store.put("restored", restored); runCurrent()
        restored.selected("old-uri"); runCurrent()
        assertEquals(BackupPhase.FAILED, restored.state.value.phase)
        assertTrue(restored.state.value.message!!.contains("中断")); assertEquals(0, exporter.saves); assertEquals(0, exporter.preparations)
    }

    @Test fun unavailablePickerAndCancellationDuringWriteDoNotReportSuccess() = exercise { model, exporter, _, store, operations ->
        model.start(); runCurrent(); model.claimPicker("id-1"); model.pickerUnavailable(); runCurrent()
        assertEquals(BackupPhase.FAILED, model.state.value.phase); assertEquals(1, exporter.discarded)
        exporter.gate = CompletableDeferred()
        model.start(); runCurrent(); model.claimPicker("id-2"); model.selected("target"); runCurrent()
        val cleanup = CompletableDeferred<Unit>(); exporter.discardGate = cleanup
        val otherStore = ViewModelStore()
        try {
            val blocked = BackupViewModel(BackupRepository { backupFixture() }, Exporter(), SavedStateHandle(), operations)
            otherStore.put("blocked", blocked); blocked.start(); otherStore.clear(); runCurrent()
            assertFalse("A non-owner cannot release the active export", operations.claim("restore"))
            store.clear(); runCurrent()
            assertNotEquals(BackupPhase.SUCCESS, model.state.value.phase); assertEquals(2, exporter.discarded)
            assertFalse("Export cleanup must finish before restore starts", operations.claim("restore"))
            cleanup.complete(Unit); runCurrent()
            assertTrue(operations.claim("restore")); operations.release("restore")
        } finally { cleanup.complete(Unit); otherStore.clear() }
    }
}
