package org.ielts.evo.android

import androidx.room.Room
import androidx.test.core.app.ApplicationProvider
import kotlinx.coroutines.*
import kotlinx.coroutines.flow.first
import org.ielts.evo.android.data.*
import org.ielts.evo.android.domain.*
import org.junit.Assert.*
import org.junit.Test

class RestoreRepositoryTest {
    private fun exercise(test: suspend CoroutineScope.(EvoDatabase, RoomBackupRestoreRepository) -> Unit) = runBlocking {
        val app = ApplicationProvider.getApplicationContext<EvoApplication>()
        val database = Room.inMemoryDatabaseBuilder(app, EvoDatabase::class.java).build()
        try { test(database, RoomBackupRestoreRepository(database)) } finally { database.close() }
    }
    @Test fun replacesAllTablesRetainingRawSnapshotsOrphanVersionsAndPreferences() = exercise { database, repository ->
        val app = ApplicationProvider.getApplicationContext<EvoApplication>()
        val theme = app.preferences.theme.first()
        val original = backupFixture().copy(attempts = emptyList(), annotations = emptyList())
        seedBackupFixture(database, original)
        val expected = elevenTableFixture()
        val before = repository.current()
        val result = repository.replace(expected, before.fingerprint)
        assertEquals(expected, RoomBackupRepository(database).capture())
        assertEquals(expected.localState(), result)
        assertEquals(2, database.annotationDao().backupVersions().size)
        assertEquals(theme, app.preferences.theme.first())
        assertEquals(5, database.openHelper.readableDatabase.version)
        assertEquals(result, repository.replace(expected, result.fingerprint))
    }
    @Test fun emptyBackupClearsEveryLearningTableAndPersistsAfterReopen() = runBlocking {
        val app = ApplicationProvider.getApplicationContext<EvoApplication>()
        val name = "restore-empty-test.db"
        app.deleteDatabase(name)
        var database = Room.databaseBuilder(app, EvoDatabase::class.java, name).build()
        try {
            seedBackupFixture(database, elevenTableFixture())
            val repository = RoomBackupRestoreRepository(database)
            repository.replace(BackupSnapshot(emptyList(), emptyList(), emptyList(), emptyList()), repository.current().fingerprint)
            database.close()
            database = Room.databaseBuilder(app, EvoDatabase::class.java, name).build()
            assertEquals(BackupCounts(0, 0, 0, 0), RoomBackupRestoreRepository(database).current().counts)
        } finally { database.close(); app.deleteDatabase(name) }
    }
    @Test fun insertFailureRollsBackEveryDeleteAndInsertion() = exercise { database, repository ->
        val original = elevenTableFixture().copy(attempts = emptyList())
        seedBackupFixture(database, original)
        database.openHelper.writableDatabase.execSQL("CREATE TRIGGER reject_restore BEFORE INSERT ON vocabulary_entries BEGIN SELECT RAISE(ABORT, 'injected failure'); END")
        var failed = false
        try { repository.replace(elevenTableFixture(), repository.current().fingerprint) } catch (_: Exception) { failed = true }
        assertTrue(failed)
        assertEquals(original, RoomBackupRepository(database).capture())
        assertEquals(0L, database.operations.generation.value)
        database.openHelper.writableDatabase.execSQL("DROP TRIGGER reject_restore")
        repository.replace(elevenTableFixture(), repository.current().fingerprint)
        assertEquals(elevenTableFixture(), RoomBackupRepository(database).capture())
    }
    @Test fun changedPreviewAndInvalidSnapshotNeverOverwriteLocalRecords() = exercise { database, repository ->
        seedBackupFixture(database)
        val preview = repository.current()
        database.readingDao().deleteAttempts(listOf("attempt-1"))
        val current = RoomBackupRepository(database).capture()
        var stale: StaleRestorePreview? = null
        try { repository.replace(elevenTableFixture(), preview.fingerprint) } catch (error: StaleRestorePreview) { stale = error }
        assertEquals(current.localState(), stale?.current)
        try { repository.replace(backupFixture().copy(annotationVersions = emptyList()), repository.current().fingerprint)
            fail("Missing relation must fail") } catch (_: IllegalArgumentException) { }
        assertEquals(current, RoomBackupRepository(database).capture())
    }
    @Test fun activeWritesDrainBeforeReplacementAndReadersSeeCompleteCommittedStates() = exercise { database, repository ->
        seedBackupFixture(database)
        val before = repository.current()
        val entered = CompletableDeferred<Unit>(); val release = CompletableDeferred<Unit>()
        val active = launch { database.operations.write { entered.complete(Unit); release.await() } }
        entered.await()
        val empty = BackupSnapshot(emptyList(), emptyList(), emptyList(), emptyList())
        val replacement = async(start = CoroutineStart.UNDISPATCHED) { repository.replace(empty, before.fingerprint) }
        assertEquals(before, repository.current())
        release.complete(Unit)
        repeat(10) { assertTrue(repository.current() in setOf(before, empty.localState())) }
        active.join(); replacement.await()
        assertEquals(empty.localState(), repository.current())
    }
}
