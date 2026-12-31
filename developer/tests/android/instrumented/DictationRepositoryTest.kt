package org.ielts.evo.android

import androidx.room.Room
import androidx.room.testing.MigrationTestHelper
import androidx.test.core.app.ApplicationProvider
import androidx.test.platform.app.InstrumentationRegistry
import java.util.UUID
import kotlinx.coroutines.*
import kotlinx.coroutines.flow.first
import org.ielts.evo.android.data.*
import org.ielts.evo.android.domain.*
import org.junit.Assert.*
import org.junit.Rule
import org.junit.Test

internal val dictationTestVoice = DictationVoice("test.offline", "Offline English fixture", "1", "en-GB", "en-GB")
internal fun dictationVocabulary(word: String = "example", meaning: String = "例子") = VocabularyEntry(
    UUID.randomUUID().toString(), word, meaning, "frozen note", createdAt = "2026-12-30T00:00:00Z", updatedAt = "2026-12-30T00:00:00Z")

class DictationRepositoryTest {
    private val app = ApplicationProvider.getApplicationContext<EvoApplication>()
    @get:Rule val migration = MigrationTestHelper(InstrumentationRegistry.getInstrumentation(), EvoDatabase::class.java)
    private fun exercise(block: suspend (EvoDatabase, RoomDictationRepository) -> Unit) = runBlocking {
        val name = "dictation-${UUID.randomUUID()}.db"
        val database = Room.databaseBuilder(app, EvoDatabase::class.java, name).build()
        try { block(database, RoomDictationRepository(database)) } finally { database.close(); app.deleteDatabase(name) }
    }
    private suspend fun seed(db: EvoDatabase): List<VocabularyEntry> {
        seedBackupFixture(db, elevenTableFixture())
        return listOf(dictationVocabulary(), dictationVocabulary(" EXAMPLE ", "示例"), dictationVocabulary("other"))
            .map { RoomVocabularyRepository(db).collect(it, 0) }
    }

    @Test fun multipleRoundsFreezeSelectionAndSurviveSourceEditsAndDeletion() = exercise { db, repository ->
        val entries = seed(db)
        val before = RoomBackupRepository(db).capture()
        val first = repository.create(entries, dictationTestVoice, null, 0)
        val second = repository.create(entries.take(1), dictationTestVoice, null, 0)
        assertEquals(2, first.items.size); assertNotEquals(first.id, second.id)
        val changed = first.heard(dictationTestVoice).input("saved input")
        repository.save(changed, 0)
        val vocabulary = RoomVocabularyRepository(db)
        vocabulary.update(entries[0], "edited", "new meaning", "new note", 0)
        vocabulary.delete(entries[1], 0)
        assertEquals(changed, repository.load(first.id)); assertEquals(second, repository.load(second.id))
        val after = RoomBackupRepository(db).capture()
        assertEquals(before.copy(vocabulary = emptyList()), after.copy(vocabulary = emptyList(), dictationDrafts = emptyList()))
        assertEquals(2, repository.drafts.first().size)
        try { repository.create(entries, dictationTestVoice, null, 0); fail() } catch (_: ChangedDictationSelection) {}
        repository.deleteDraft(changed, 0)
        assertEquals(listOf(second.id), repository.drafts.first().map { it.id })
    }

    @Test fun randomSelectionRevalidatesTheCompleteCollectionAndLimitsDistinctWords() = exercise { db, repository ->
        seed(db)
        val collection = RoomVocabularyRepository(db)
        val all = collection.entries.first()
        val round = repository.create(all, dictationTestVoice, 10, 0)
        assertEquals(all.map { DictationComparison.normalize(it.word) }.distinct().size, round.items.size)
        collection.collect(dictationVocabulary("new-word"), 0)
        try { repository.create(all, dictationTestVoice, 20, 0); fail() } catch (_: ChangedDictationSelection) {}
        assertEquals(listOf(round.id), repository.drafts.first().map { it.id })
    }

    @Test fun wordSubmissionAndFinalizationAreIdempotentAndPreserveOtherRounds() = exercise { db, repository ->
        val entries = seed(db)
        var round = repository.create(entries, dictationTestVoice, null, 0)
        val untouched = repository.create(entries.take(1), dictationTestVoice, null, 0)
        try { repository.submit(round, false, 0); fail() } catch (_: IllegalArgumentException) {}
        round = round.heard(dictationTestVoice).input(round.items[0].word.uppercase())
        repository.save(round, 0)
        val feedback = requireNotNull(repository.submit(round, false, 0).draft)
        assertEquals(feedback, repository.submit(round, false, 0).draft)
        assertTrue(feedback.current.answer!!.correct)
        val next = feedback.next().heard(dictationTestVoice).input("unknown")
        repository.save(next, 0)
        val result = requireNotNull(repository.submit(next, true, 0).attempt)
        assertEquals(result, repository.submit(next, true, 0).attempt)
        assertEquals(1, result.correct); assertEquals(2, result.total)
        assertNull(db.dictationDao().draft(round.id)); assertEquals(untouched, repository.load(untouched.id))
        assertEquals(1, repository.attempts.first().size)
        repository.deleteAttempt(result.id, 0); repository.deleteAttempt(result.id, 0)
        assertEquals(untouched, repository.load(untouched.id))
    }

    @Test fun failedFinalInsertRollsBackAndStaleSavesCannotRecreateACompletedRound() = exercise { db, repository ->
        val entries = seed(db)
        val original = repository.create(entries.take(1), dictationTestVoice, null, 0)
        val ready = original.heard(dictationTestVoice).input(original.items[0].word)
        repository.save(ready, 0)
        db.openHelper.writableDatabase.execSQL("CREATE TRIGGER reject_dictation BEFORE INSERT ON dictation_attempts BEGIN SELECT RAISE(ABORT, 'injected'); END")
        val before = RoomBackupRepository(db).capture()
        try { repository.submit(ready, false, 0); fail() } catch (_: android.database.sqlite.SQLiteException) {}
        assertEquals(before, RoomBackupRepository(db).capture())
        db.openHelper.writableDatabase.execSQL("DROP TRIGGER reject_dictation")
        repository.submit(ready, false, 0)
        try { repository.save(ready.revise(), 0); fail() } catch (_: IllegalArgumentException) {}
        assertEquals(1, db.dictationDao().attempts().size)
    }

    @Test fun restoreRejectsQueuedOldGenerationAndRevisionsWithoutChangingOtherData() = exercise { db, repository ->
        val round = repository.create(seed(db).take(1), dictationTestVoice, null, 0)
        val saved = round.input("saved"); repository.save(saved, 0)
        try { repository.save(round.input("stale"), 0); fail() } catch (_: IllegalArgumentException) {}
        val before = RoomBackupRepository(db).capture()
        val entered = CompletableDeferred<Unit>(); val release = CompletableDeferred<Unit>()
        coroutineScope {
            val replacement = launch { db.operations.replace { entered.complete(Unit); release.await() } }
            entered.await()
            val pending = async { runCatching { repository.save(saved.input("queued"), 0) } }
            release.complete(Unit); replacement.join(); assertTrue(pending.await().isFailure)
        }
        assertEquals(before, RoomBackupRepository(db).capture())
    }

    @Test fun schemaFiveMigrationPreservesAllElevenTablesAndAddsEmptyDictation() = runBlocking {
        val name = "dictation-migration.db"; app.deleteDatabase(name)
        var database = Room.databaseBuilder(app, EvoDatabase::class.java, name).build()
        try {
            val expected = elevenTableFixture(); seedBackupFixture(database, expected)
            database.openHelper.writableDatabase.execSQL("DROP TABLE vocabulary_study")
            database.openHelper.writableDatabase.execSQL("DROP TABLE dictation_drafts")
            database.openHelper.writableDatabase.execSQL("DROP TABLE dictation_attempts")
            val schema = InstrumentationRegistry.getInstrumentation().context.assets
                .open("org.ielts.evo.android.data.EvoDatabase/5.json").bufferedReader().use { it.readText() }
            val hash = org.json.JSONObject(schema).getJSONObject("database").getString("identityHash")
            database.openHelper.writableDatabase.execSQL("UPDATE room_master_table SET identity_hash = ?", arrayOf(hash))
            database.openHelper.writableDatabase.version = 5; database.close()
            migration.runMigrationsAndValidate(name, 6, true, EvoDatabase.MIGRATION_5_6).close()
            database = Room.databaseBuilder(app, EvoDatabase::class.java, name).addMigrations(EvoDatabase.MIGRATION_5_6, EvoDatabase.MIGRATION_6_7).build()
            assertEquals(expected, RoomBackupRepository(database).capture())
            assertTrue(database.dictationDao().drafts().isEmpty()); assertTrue(database.dictationDao().attempts().isEmpty())
        } finally { database.close(); app.deleteDatabase(name) }
    }
}
