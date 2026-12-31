package org.ielts.evo.android

import androidx.room.Room
import androidx.room.testing.MigrationTestHelper
import androidx.test.core.app.ApplicationProvider
import androidx.test.platform.app.InstrumentationRegistry
import kotlinx.coroutines.runBlocking
import org.ielts.evo.android.data.*
import org.ielts.evo.android.domain.*
import org.junit.Assert.*
import org.junit.Rule
import org.junit.Test

class MistakeMigrationTest {
    private val app = ApplicationProvider.getApplicationContext<EvoApplication>()
    @get:Rule val migration = MigrationTestHelper(InstrumentationRegistry.getInstrumentation(), EvoDatabase::class.java)
    private fun seed(name: String, value: BackupSnapshot) {
        migration.createDatabase(name, 3).use { db ->
            value.drafts.forEach { db.execSQL("INSERT INTO drafts VALUES (?, ?, ?, ?, ?, ?)", arrayOf(it.assetId, it.draftId, it.revision, it.updatedAt, it.draftJson, it.assetJson)) }
            value.attempts.forEach { db.execSQL("INSERT INTO attempts VALUES (?, ?, ?, ?, ?, ?, ?, ?)", arrayOf(it.id, it.assetId, it.title, it.submittedAt, it.correct, it.total, it.durationMs, it.attemptJson)) }
            value.annotationVersions.forEach { db.execSQL("INSERT INTO annotation_versions VALUES (?, ?, ?, ?, ?)", arrayOf(it.id, it.assetId, it.title, it.createdAt, it.assetJson)) }
            value.annotations.forEach { db.execSQL("INSERT INTO annotations VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)", arrayOf(it.id, it.versionId, it.blockIndex, it.start, it.end, it.quote, it.note, it.createdAt, it.updatedAt, it.revision)) }
            value.setDrafts.forEach { db.execSQL("INSERT INTO set_drafts VALUES (?, ?, ?, ?, ?, ?)", arrayOf(it.setId, it.draftId, it.revision, it.updatedAt, it.draftJson, it.snapshotJson)) }
            value.setAttempts.forEach { db.execSQL("INSERT INTO set_attempts VALUES (?, ?, ?, ?, ?, ?, ?, ?)", arrayOf(it.id, it.setId, it.title, it.submittedAt, it.correct, it.total, it.durationMs, it.attemptJson)) }
        }
    }
    private fun open(name: String) = Room.databaseBuilder(app, EvoDatabase::class.java, name).addMigrations(EvoDatabase.MIGRATION_3_4, EvoDatabase.MIGRATION_4_5, EvoDatabase.MIGRATION_5_6, EvoDatabase.MIGRATION_6_7).build()
    private inline fun <T> EvoDatabase.useDatabase(block: (EvoDatabase) -> T): T = try { block(this) } finally { close() }

    @Test fun emptyAndPopulatedSchemaThreeBackfillPreservesAllOriginalColumns() = runBlocking {
        for (data in listOf(BackupSnapshot(emptyList(), emptyList(), emptyList(), emptyList()), sixTableFixture())) {
            val name = "mistake-migration.db"; app.deleteDatabase(name)
            try {
                seed(name, data)
                migration.runMigrationsAndValidate(name, 4, true, EvoDatabase.MIGRATION_3_4, EvoDatabase.MIGRATION_4_5, EvoDatabase.MIGRATION_5_6).close()
                repeat(2) { open(name).useDatabase { db -> assertEquals(data.backfillMistakes(), RoomBackupRepository(db).capture()) } }
            } finally { app.deleteDatabase(name) }
        }
    }

    @Test fun deletedBackfilledMistakeDoesNotReappearOnReopen() = runBlocking {
        val name = "mistake-migration-delete.db"; app.deleteDatabase(name)
        try {
            seed(name, sixTableFixture())
            var removed = ""
            open(name).useDatabase { db ->
                removed = db.mistakeReviewDao().entries().first().id
                RoomMistakeReviewRepository(db).delete(removed)
            }
            open(name).useDatabase { db -> assertNull(db.mistakeReviewDao().entry(removed)) }
        } finally { app.deleteDatabase(name) }
    }

    @Test fun malformedSourceRollsBackSchemaAndOriginalRows() {
        val name = "mistake-migration-invalid.db"; app.deleteDatabase(name)
        try {
            seed(name, backupFixture().let { it.copy(attempts = it.attempts.map { row -> row.copy(attemptJson = "{}") }) })
            try { open(name).useDatabase { it.openHelper.writableDatabase }; fail("Expected migration failure") } catch (_: kotlinx.serialization.SerializationException) {}
            android.database.sqlite.SQLiteDatabase.openDatabase(app.getDatabasePath(name).path, null, android.database.sqlite.SQLiteDatabase.OPEN_READONLY).use { db ->
                assertEquals(3, db.version)
                db.rawQuery("SELECT attemptJson FROM attempts", null).use { assertTrue(it.moveToFirst()); assertEquals("{}", it.getString(0)) }
                db.rawQuery("SELECT name FROM sqlite_master WHERE name = 'mistakes'", null).use { assertFalse(it.moveToFirst()) }
            }
        } finally { app.deleteDatabase(name) }
    }
}
