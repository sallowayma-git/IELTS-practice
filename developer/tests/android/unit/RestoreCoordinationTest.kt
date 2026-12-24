package org.ielts.evo.android

import java.io.File
import java.nio.file.Files
import kotlinx.coroutines.*
import org.ielts.evo.android.data.*
import org.junit.Assert.*
import org.junit.Test

class RestoreCoordinationTest {
    @Test fun restoreWaitsForActiveWritesAndRejectsQueuedOldGeneration() = runBlocking {
        val operations = LearningDataCoordinator()
        val entered = CompletableDeferred<Unit>(); val finish = CompletableDeferred<Unit>()
        val writer = launch { operations.write { entered.complete(Unit); finish.await() } }
        entered.await()
        val restored = launch(start = CoroutineStart.UNDISPATCHED) { operations.replace { } }
        var obsoleteRan = false
        val obsolete = async(start = CoroutineStart.UNDISPATCHED) {
            runCatching { operations.write { obsoleteRan = true } }.isFailure
        }
        assertFalse(restored.isCompleted)
        finish.complete(Unit); writer.join(); restored.join()
        assertTrue(obsolete.await()); assertFalse(obsoleteRan)
        operations.write { assertEquals(1L, operations.generation.value) }
    }
    @Test fun failedReplacementKeepsGenerationAndBackupActionsAreExclusive() = runBlocking {
        val operations = LearningDataCoordinator()
        assertTrue(operations.claim("export")); assertFalse(operations.claim("restore"))
        operations.release("restore"); assertFalse(operations.claim("restore"))
        operations.release("export"); assertTrue(operations.claim("restore"))
        try { operations.replace { error("rollback") } } catch (_: IllegalStateException) { }
        assertEquals(0L, operations.generation.value)
    }
    @Test fun journalPersistsOnlyFingerprintsAndCanBeClearedAfterRestart() = runBlocking {
        val directory = Files.createTempDirectory("evo-restore-journal").toFile()
        try {
            val file = File(directory, "operation.json")
            val record = RestoreOperationRecord("operation", "a".repeat(64), "b".repeat(64))
            FileRestoreJournal(file).begin(record)
            assertEquals(record, FileRestoreJournal(file).read())
            FileRestoreJournal(file).clear()
            assertNull(FileRestoreJournal(file).read())
        } finally { directory.listFiles()?.forEach { it.delete() }; directory.delete() }
    }
}
