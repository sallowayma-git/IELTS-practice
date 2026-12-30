package org.ielts.evo.android

import androidx.room.Room
import androidx.test.core.app.ApplicationProvider
import java.io.File
import kotlinx.coroutines.runBlocking
import kotlinx.serialization.encodeToString
import org.ielts.evo.android.data.*
import org.ielts.evo.android.domain.*
import org.junit.Assert.*
import org.junit.Test

/** Deterministic thirteen-category fixture; JSON whitespace is intentionally retained. */
internal fun thirteenTableFixture(): BackupSnapshot {
    val base = elevenTableFixture()
    val entry = EvoJson.decodeFromString<VocabularyEntry>(base.vocabulary.single().entryJson)
    val item = DictationItem(DictationComparison.normalize(entry.word), listOf(entry))
    val other = entry.copy(id = "883931bf-0f2b-462d-bd98-6af65522a2fa", word = "ice cream", meaning = "冰淇淋", contexts = emptyList())
    val second = DictationItem("ice cream", listOf(other))
    val start = "2026-12-30T00:00:00Z"; val end = "2026-12-30T00:01:00Z"
    val feedback = DictationDraft("8ffebd5c-b49b-4579-9744-97788022929e", listOf(item, second),
        listOf(DictationProgress("FIXTURE", 2, dictationTestVoice, DictationAnswer("FIXTURE", false, true, end)), DictationProgress()),
        dictationTestVoice, start, end, durationMs = 45321, revision = 8)
    val input = DictationDraft("983cf41c-2d7d-46f6-8374-f15d9780b8a3", listOf(second),
        listOf(DictationProgress("partial 😀")), dictationTestVoice, start, end, durationMs = 5678, revision = 3, paused = true)
    val completed = DictationDraft("c1a1e731-c047-4614-9553-0a615f63e5ed", listOf(item),
        listOf(DictationProgress("fixturex", 1, dictationTestVoice, DictationAnswer("fixturex", false, false, end))),
        dictationTestVoice, start, end, durationMs = 12345, revision = 4)
    val result = DictationAttempt(completed.id, end, completed)
    return base.copy(dictationDrafts = listOf(feedback, input).map {
        BackupDictationDraft(it.id, it.revision, it.updatedAt, "\n " + EvoJson.encodeToString(it) + " \n")
    }, dictationAttempts = listOf(BackupDictationAttempt(result.id, end, result.correct, result.total,
        completed.durationMs, " " + EvoJson.encodeToString(result) + "\n"))).canonical().also { it.validate() }
}

class DictationBackupTest {
    @Test fun thirteenCategoriesReplaceRoundTripAndReopenWithExactFrozenJson() = runBlocking {
        val app = ApplicationProvider.getApplicationContext<EvoApplication>()
        val name = "dictation-roundtrip.db"; app.deleteDatabase(name)
        var db = Room.databaseBuilder(app, EvoDatabase::class.java, name).build()
        val file = File(app.filesDir, "dictation-roundtrip.zip")
        val stage = File(app.cacheDir, "dictation-roundtrip")
        try {
            seedBackupFixture(db, thirteenTableFixture())
            val before = RoomBackupRepository(db).capture()
            BackupArchive.write(file, before, "2026-12-30T01:00:00Z", BuildConfig.APPLICATION_ID, BuildConfig.VERSION_NAME, BuildConfig.VERSION_CODE)
            val importer = FileBackupImporter(stage, BackupSource { file.inputStream() }, BuildConfig.APPLICATION_ID)
            importer.initialize(); val prepared = importer.prepare("roundtrip")
            assertEquals(before, prepared.snapshot)
            assertEquals(2, prepared.manifest.counts.dictationDrafts); assertEquals(1, prepared.manifest.counts.dictationAttempts)
            val restore = RoomBackupRestoreRepository(db)
            restore.replace(BackupSnapshot(emptyList(), emptyList(), emptyList(), emptyList()), before.fingerprint())
            assertEquals(BackupCounts(0, 0, 0, 0), RoomBackupRepository(db).capture().counts())
            importer.verify(prepared); restore.replace(prepared.snapshot, restore.current().fingerprint)
            assertEquals(before, RoomBackupRepository(db).capture())
            importer.discard(prepared); db.close()
            db = Room.databaseBuilder(app, EvoDatabase::class.java, name).build()
            assertEquals(before, RoomBackupRepository(db).capture())
        } finally { db.close(); app.deleteDatabase(name); file.delete() }
    }

    @Test fun dictationWriteFailureRollsBackEveryLearningCategory() = runBlocking {
        val app = ApplicationProvider.getApplicationContext<EvoApplication>()
        val db = Room.inMemoryDatabaseBuilder(app, EvoDatabase::class.java).build()
        try {
            seedBackupFixture(db, elevenTableFixture())
            val before = RoomBackupRepository(db).capture()
            val restore = RoomBackupRestoreRepository(db)
            db.openHelper.writableDatabase.execSQL("CREATE TRIGGER reject_dictation_restore BEFORE INSERT ON dictation_attempts BEGIN SELECT RAISE(ABORT, 'injected'); END")
            try { restore.replace(thirteenTableFixture(), before.fingerprint()); fail() } catch (_: android.database.sqlite.SQLiteException) {}
            assertEquals(before, RoomBackupRepository(db).capture()); assertEquals(0L, db.operations.generation.value)
            db.openHelper.writableDatabase.execSQL("DROP TRIGGER reject_dictation_restore")
            restore.replace(thirteenTableFixture(), before.fingerprint())
            assertEquals(thirteenTableFixture(), RoomBackupRepository(db).capture())
        } finally { db.close() }
    }
}
