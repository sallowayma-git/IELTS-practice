package org.ielts.evo.android

import androidx.room.Room
import androidx.room.withTransaction
import androidx.test.core.app.ApplicationProvider
import kotlinx.coroutines.*
import kotlinx.coroutines.flow.first
import kotlinx.serialization.encodeToString
import org.ielts.evo.android.data.*
import org.ielts.evo.android.domain.*
import org.junit.Assert.*
import org.junit.Test

class BackupRepositoryTest {
    @Test fun completeSnapshotPreservesRawDataAndThemeAndExcludesDeletedAttempts() = runBlocking {
        val app = ApplicationProvider.getApplicationContext<EvoApplication>()
        val database = Room.inMemoryDatabaseBuilder(app, EvoDatabase::class.java).build()
        try {
            val theme = app.preferences.theme.first()
            seedBackupFixture(database)
            val repository = RoomBackupRepository(database)
            assertEquals(backupFixture(), repository.capture())
            database.readingDao().deleteAttempts(listOf("attempt-1"))
            val after = repository.capture()
            assertTrue(after.attempts.isEmpty())
            assertEquals(backupFixture().copy(attempts = emptyList()), after)
            after.validate()
            assertEquals(theme, app.preferences.theme.first())
        } finally { database.close() }
    }

    @Test fun emptyAndInvalidStoredJsonAreNotSilentlyOmitted() = runBlocking {
        val app = ApplicationProvider.getApplicationContext<EvoApplication>()
        val database = Room.inMemoryDatabaseBuilder(app, EvoDatabase::class.java).build()
        try {
            val repository = RoomBackupRepository(database)
            assertEquals(BackupCounts(0, 0, 0, 0), repository.capture().counts())
            seedBackupFixture(database)
            database.openHelper.writableDatabase.execSQL("UPDATE drafts SET draftJson = '{}' ")
            val captured = repository.capture()
            assertEquals(1, captured.drafts.size)
            try { captured.validate(); fail("Corrupt record must fail export") } catch (_: IllegalArgumentException) {}
            assertEquals("{}", database.readingDao().backupDrafts().single().draftJson)
        } finally { database.close() }
    }

    @Test fun concurrentTransactionsNeverProduceMixedGenerations() = runBlocking {
        val app = ApplicationProvider.getApplicationContext<EvoApplication>()
        val database = Room.inMemoryDatabaseBuilder(app, EvoDatabase::class.java).build()
        try {
            seedBackupFixture(database)
            val repository = RoomBackupRepository(database)
            val original = EvoJson.decodeFromString<Attempt>(backupFixture().attempts.single().attemptJson)
            suspend fun generation(index: Int) = database.withTransaction {
                val time = "2026-12-23T01:00:${index.toString().padStart(2, '0')}Z"
                val sql = database.openHelper.writableDatabase
                sql.execSQL("UPDATE drafts SET updatedAt = ?", arrayOf(time))
                sql.execSQL("UPDATE attempts SET submittedAt = ?, attemptJson = ?", arrayOf(time, EvoJson.encodeToString(original.copy(submittedAt = time))))
                sql.execSQL("UPDATE annotation_versions SET createdAt = ?", arrayOf(time))
                sql.execSQL("UPDATE annotations SET createdAt = ?, updatedAt = ?", arrayOf(time, time))
            }
            generation(0)
            val writer = launch(Dispatchers.Default) { repeat(50) { generation(it); yield() } }
            repeat(75) {
                val snapshot = repository.capture()
                snapshot.validate()
                val times = snapshot.drafts.map { it.updatedAt } + snapshot.attempts.map { it.submittedAt } +
                    snapshot.annotationVersions.map { it.createdAt } + snapshot.annotations.map { it.createdAt }
                assertEquals(1, times.distinct().size)
                yield()
            }
            writer.join()

            // Exercise the actual save/submit/delete transactions as well. Every
            // observed export must equal one complete committed repository state.
            database.clearAllTables()
            val reading = RoomReadingRepository.create(app, database)
            val committed = mutableSetOf(repository.capture())
            val lifecycle = launch(Dispatchers.Default) {
                repeat(15) {
                    val session = reading.openDraft("p1-high-24")
                    committed += repository.capture()
                    val saved = session.draft.copy(revision = 1, durationMs = 1234,
                        answers = mapOf("q1" to listOf("FALSE")))
                    reading.saveDraft(saved)
                    committed += repository.capture()
                    val attempt = reading.submit(saved)
                    committed += repository.capture()
                    reading.deleteAttempts(setOf(attempt.id))
                    committed += repository.capture()
                }
            }
            val observed = (0 until 100).map { repository.capture().also { it.validate(); yield() } }
            lifecycle.join()
            assertTrue(observed.all { it in committed })
            val retained = repository.capture()
            assertEquals(BackupCounts(0, 0, 0, 0), retained.copy(mistakeSources = emptyList(), mistakes = emptyList()).counts())
            assertEquals(15, retained.mistakeSources.size)
            val expected = retained.mistakeSources.flatMap { row ->
                val source = EvoJson.decodeFromString<MistakeSourceSnapshot>(row.snapshotJson)
                collectMistakes(source.kind, source.attemptJson).entries
            }
            assertEquals(expected.map { it.id }.toSet(), retained.mistakes.map { it.id }.toSet())
        } finally { database.close() }
    }
}
