package org.ielts.evo.android

import androidx.room.Room
import androidx.room.testing.MigrationTestHelper
import androidx.test.core.app.ApplicationProvider
import androidx.test.platform.app.InstrumentationRegistry
import java.util.UUID
import kotlinx.coroutines.*
import org.ielts.evo.android.data.*
import org.ielts.evo.android.domain.*
import org.junit.Assert.*
import org.junit.Rule
import org.junit.Test

class VocabularyRepositoryTest {
    private val app = ApplicationProvider.getApplicationContext<EvoApplication>()
    @get:Rule val migration = MigrationTestHelper(InstrumentationRegistry.getInstrumentation(), EvoDatabase::class.java)
    private fun entry(meaning: String = "释义") = VocabularyEntry(UUID.randomUUID().toString(), "example", meaning, "原笔记",
        createdAt = "2026-12-29T00:00:00Z", updatedAt = "2026-12-29T00:00:00Z")
    private fun exercise(block: suspend (EvoDatabase, RoomVocabularyRepository) -> Unit) = runBlocking {
        val name = "vocabulary-${UUID.randomUUID()}.db"
        val db = Room.databaseBuilder(app, EvoDatabase::class.java, name).build()
        try { block(db, RoomVocabularyRepository(db)) } finally { db.close(); app.deleteDatabase(name) }
    }

    @Test fun duplicateCollectionMergesDistinctContextsAndPreservesNotes() = exercise { db, repository ->
        val base = elevenTableFixture()
        val source = EvoJson.decodeFromString<VocabularyEntry>(base.vocabulary.single().entryJson).contexts.single()
        val first = repository.collect(entry().copy(contexts = listOf(source)), 0)
        val duplicate = entry().copy(word = "\u0085 EXAMPLE \u3000", meaning = "\u0085\u00a0释义\u3000", note = "不得覆盖", contexts = listOf(source))
        assertEquals(first, repository.collect(duplicate, 0))
        val another = source.copy(start = source.start + 1, quote = source.quote.substring(1))
        val merged = repository.collect(duplicate.copy(contexts = listOf(another)), 0)
        assertEquals(first.id, merged.id); assertEquals("原笔记", merged.note)
        assertEquals(2, merged.contexts.size); assertEquals(1L, merged.revision)
        val dictionary = DictionaryEntry("example", "example", "", "n. example", "例子", "")
        assertEquals(merged, repository.collect(duplicate.copy(dictionary = dictionary), 0))
        assertNull(repository.get(first.id).dictionary) // Collecting again must not revoke custom-headword editing.
        repository.collect(entry("另一义项"), 0)
        assertEquals(2, db.vocabularyDao().backup().size)
    }

    @Test fun editsCheckRevisionAndIdentityAndFailedWritesLeaveAllTablesUntouched() = exercise { db, repository ->
        seedBackupFixture(db, tenTableFixture())
        val first = repository.collect(entry(), 0)
        val second = repository.collect(entry("另一义项"), 0)
        val before = RoomBackupRepository(db).capture()
        try { repository.update(second, "example", first.meaning, "输入仍保留", 0); fail() }
        catch (duplicate: DuplicateVocabulary) { assertEquals(first, duplicate.existing) }
        assertEquals(before, RoomBackupRepository(db).capture())
        val edited = repository.update(first, "custom-word", first.meaning, "更新笔记", 0)
        try { repository.update(first, "stale", first.meaning, "过期", 0); fail() } catch (_: IllegalArgumentException) {}
        try { repository.delete(first, 0); fail() } catch (_: IllegalArgumentException) {}
        assertEquals(edited, repository.get(first.id))
        assertEquals(before.copy(vocabulary = emptyList()), RoomBackupRepository(db).capture().copy(vocabulary = emptyList()))
        db.openHelper.writableDatabase.execSQL("CREATE TRIGGER reject_vocabulary BEFORE INSERT ON vocabulary_entries BEGIN SELECT RAISE(ABORT, 'test failure'); END")
        try { repository.collect(entry("failure"), 0); fail() } catch (_: android.database.sqlite.SQLiteException) {}
        assertEquals(2, db.vocabularyDao().backup().size)
        repository.delete(edited, 0); repository.delete(edited, 0)
        assertEquals(listOf(second.id), db.vocabularyDao().backup().map { it.id })
    }

    @Test fun replacementRejectsDelayedEditsAndQueuedCollections() = exercise { db, repository ->
        val first = repository.collect(entry(), 0)
        val before = RoomBackupRepository(db).capture()
        val entered = CompletableDeferred<Unit>(); val release = CompletableDeferred<Unit>()
        coroutineScope {
            val restore = launch { db.operations.replace { entered.complete(Unit); release.await() } }
            entered.await()
            val pending = async { runCatching { repository.collect(entry("queued"), 0) } }
            release.complete(Unit); restore.join(); assertTrue(pending.await().isFailure)
        }
        try { repository.update(first, first.word, "stale", "", 0); fail() } catch (_: IllegalStateException) {}
        assertEquals(before, RoomBackupRepository(db).capture())
    }

    @Test fun schemaFourMigrationPreservesEveryOriginalRowAndReopensSavedSnapshots() = runBlocking {
        val name = "vocabulary-migration.db"; app.deleteDatabase(name)
        // A fully populated current database, reduced to the exact exported v4 schema,
        // exercises every original column through the additive migration.
        val before = tenTableFixture()
        var db = Room.databaseBuilder(app, EvoDatabase::class.java, name).build()
        try {
            seedBackupFixture(db, before)
            db.openHelper.writableDatabase.execSQL("DROP TABLE vocabulary_study")
            db.openHelper.writableDatabase.execSQL("DROP TABLE dictation_drafts")
            db.openHelper.writableDatabase.execSQL("DROP TABLE dictation_attempts")
            db.openHelper.writableDatabase.execSQL("DROP TABLE vocabulary_entries")
            db.openHelper.writableDatabase.execSQL("UPDATE room_master_table SET identity_hash = '1c8770256c902348d89bc92d3073b334'")
            db.openHelper.writableDatabase.version = 4
            db.close()
            migration.runMigrationsAndValidate(name, 5, true, EvoDatabase.MIGRATION_4_5, EvoDatabase.MIGRATION_5_6).close()
            db = Room.databaseBuilder(app, EvoDatabase::class.java, name).addMigrations(EvoDatabase.MIGRATION_4_5, EvoDatabase.MIGRATION_5_6, EvoDatabase.MIGRATION_6_7).build()
            assertEquals(before, RoomBackupRepository(db).capture())
            val entry = EvoJson.decodeFromString<VocabularyEntry>(elevenTableFixture().vocabulary.single().entryJson).copy(revision = 0)
            RoomVocabularyRepository(db).collect(entry, 0)
            db.readingDao().clearAttempts()
            db.close()
            db = Room.databaseBuilder(app, EvoDatabase::class.java, name).build()
            assertEquals(entry, RoomVocabularyRepository(db).get(entry.id))
        } finally { db.close(); app.deleteDatabase(name) }
    }
}
