package org.ielts.evo.android

import android.content.Context
import android.database.sqlite.SQLiteConstraintException
import androidx.room.Room
import androidx.room.testing.MigrationTestHelper
import androidx.test.core.app.ApplicationProvider
import androidx.test.platform.app.InstrumentationRegistry
import java.util.UUID
import kotlinx.coroutines.runBlocking
import kotlinx.serialization.encodeToString
import org.ielts.evo.android.data.*
import org.ielts.evo.android.domain.*
import org.junit.Assert.*
import org.junit.Rule
import org.junit.Test

class MigrationCompatibilityTest {
    private val context = ApplicationProvider.getApplicationContext<Context>()
    @get:Rule val migration = MigrationTestHelper(InstrumentationRegistry.getInstrumentation(), EvoDatabase::class.java)
    private fun open(name: String) = Room.databaseBuilder(context, EvoDatabase::class.java, name)
        .addMigrations(EvoDatabase.MIGRATION_1_2, EvoDatabase.MIGRATION_2_3, EvoDatabase.MIGRATION_3_4, EvoDatabase.MIGRATION_4_5, EvoDatabase.MIGRATION_5_6, EvoDatabase.MIGRATION_6_7).build()

    @Test fun versionTwoEmptyAndPopulatedMigrationPreservesEveryColumnAndRawJson() = runBlocking {
        for (populated in listOf(false, true)) {
            val name = "v2-migration-${UUID.randomUUID()}.db"
            val expected = if (populated) backupFixture() else BackupSnapshot(emptyList(), emptyList(), emptyList(), emptyList())
            try {
                migration.createDatabase(name, 2).apply {
                    expected.drafts.forEach { execSQL("INSERT INTO drafts VALUES (?, ?, ?, ?, ?, ?)",
                        arrayOf<Any>(it.assetId, it.draftId, it.revision, it.updatedAt, it.draftJson, it.assetJson)) }
                    expected.attempts.forEach { execSQL("INSERT INTO attempts VALUES (?, ?, ?, ?, ?, ?, ?, ?)",
                        arrayOf<Any>(it.id, it.assetId, it.title, it.submittedAt, it.correct, it.total, it.durationMs, it.attemptJson)) }
                    expected.annotationVersions.forEach { execSQL("INSERT INTO annotation_versions VALUES (?, ?, ?, ?, ?)",
                        arrayOf<Any>(it.id, it.assetId, it.title, it.createdAt, it.assetJson)) }
                    expected.annotations.forEach { execSQL("INSERT INTO annotations VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
                        arrayOf<Any>(it.id, it.versionId, it.blockIndex, it.start, it.end, it.quote, it.note, it.createdAt, it.updatedAt, it.revision)) }
                    close()
                }
                migration.runMigrationsAndValidate(name, 7, true, EvoDatabase.MIGRATION_2_3, EvoDatabase.MIGRATION_3_4, EvoDatabase.MIGRATION_4_5, EvoDatabase.MIGRATION_5_6, EvoDatabase.MIGRATION_6_7).close()
                repeat(2) {
                    val db = open(name)
                    try {
                        assertEquals(7, db.openHelper.readableDatabase.version)
                        assertEquals(expected.backfillMistakes(), RoomBackupRepository(db).capture())
                    } finally { db.close() }
                }
            } finally { context.deleteDatabase(name) }
        }
    }

    @Test fun emptyVersionOneMigratesAndRemainsEmptyAfterReopen() = runBlocking {
        val name = "empty-migration-${UUID.randomUUID()}.db"
        try {
            migration.createDatabase(name, 1).close()
            migration.runMigrationsAndValidate(name, 7, true, EvoDatabase.MIGRATION_1_2, EvoDatabase.MIGRATION_2_3, EvoDatabase.MIGRATION_3_4, EvoDatabase.MIGRATION_4_5, EvoDatabase.MIGRATION_5_6, EvoDatabase.MIGRATION_6_7).close()
            repeat(2) {
                val database = open(name)
                try {
                    assertEquals(7, database.openHelper.readableDatabase.version)
                    assertEquals(BackupCounts(0, 0, 0, 0), RoomBackupRepository(database).capture().counts())
                } finally { database.close() }
            }
        } finally { context.deleteDatabase(name) }
    }

    @Test fun multipleRawSnapshotsAndNewAnnotationConstraintsSurviveMigration() = runBlocking {
        val name = "raw-migration-${UUID.randomUUID()}.db"
        val assets = phaseOnePack().assets.take(2)
        val drafts = assets.mapIndexed { index, asset ->
            val draft = Draft("migration-draft-$index", asset.id, "2026-12-18T01:02:03Z",
                answers = mapOf("q1" to listOf("保留 😀 $index")), marked = setOf("q1"),
                pane = "questions", currentQuestionId = "q1", passageIndex = 2, passageOffset = 37,
                questionIndex = 1, questionOffset = 8, durationMs = 76543, revision = 41L + index)
            DraftEntity(asset.id, draft.id, draft.revision, "2026-12-19T04:05:06Z",
                "\n " + EvoJson.encodeToString(draft) + " \n", " " + EvoJson.encodeToString(asset) + "\n")
        }
        val attempts = assets.mapIndexed { index, asset ->
            val draft = EvoJson.decodeFromString<Draft>(drafts[index].draftJson).copy(id = "migration-attempt-$index")
            val attempt = Attempt(draft.id, draft, "2026-12-20T07:08:09Z", asset, ReadingScorer.score(asset, draft.answers))
            AttemptEntity(attempt.id, asset.id, asset.title, attempt.submittedAt, attempt.score.correct,
                attempt.score.total, draft.durationMs, "\n  " + EvoJson.encodeToString(attempt) + "\n")
        }
        try {
            migration.createDatabase(name, 1).apply {
                drafts.forEach { execSQL("INSERT INTO drafts VALUES (?, ?, ?, ?, ?, ?)",
                    arrayOf(it.assetId, it.draftId, it.revision, it.updatedAt, it.draftJson, it.assetJson)) }
                attempts.forEach { execSQL("INSERT INTO attempts VALUES (?, ?, ?, ?, ?, ?, ?, ?)",
                    arrayOf(it.id, it.assetId, it.title, it.submittedAt, it.correct, it.total, it.durationMs, it.attemptJson)) }
                close()
            }
            migration.runMigrationsAndValidate(name, 7, true, EvoDatabase.MIGRATION_1_2, EvoDatabase.MIGRATION_2_3, EvoDatabase.MIGRATION_3_4, EvoDatabase.MIGRATION_4_5, EvoDatabase.MIGRATION_5_6, EvoDatabase.MIGRATION_6_7).close()
            repeat(2) { pass ->
                val database = open(name)
                try {
                    assertEquals(drafts.sortedBy { it.assetId }, database.readingDao().backupDrafts())
                    assertEquals(attempts.sortedBy { it.id }, database.readingDao().backupAttempts())
                    val reading = RoomReadingRepository(database) { phaseOnePack() }
                    drafts.forEach { assertEquals(EvoJson.decodeFromString<Draft>(it.draftJson), reading.openDraft(it.assetId).draft) }
                    attempts.forEach { assertEquals(EvoJson.decodeFromString<Attempt>(it.attemptJson), reading.attempt(it.id)) }
                    if (pass == 0) {
                        assertTrue(database.annotationDao().backupVersions().isEmpty())
                        assertTrue(database.annotationDao().backupAnnotations().isEmpty())
                        RoomAnnotationRepository(database).create(assets[0], AnnotationContent.anchor(assets[0], 0, 0, 4), "迁移后 😀", "migration-note")
                    }
                    val note = database.annotationDao().backupAnnotations().single()
                    assertEquals("迁移后 😀", note.note)
                    for (invalid in listOf(note.copy(id = "duplicate-anchor"), note.copy(id = "missing-version", versionId = "absent"))) {
                        try { database.annotationDao().insert(invalid); fail("Migrated annotation constraint was not enforced") }
                        catch (_: SQLiteConstraintException) { /* expected */ }
                    }
                    assertEquals(listOf(note), database.annotationDao().backupAnnotations())
                    assertEquals(drafts.sortedBy { it.assetId }, database.readingDao().backupDrafts())
                    assertEquals(attempts.sortedBy { it.id }, database.readingDao().backupAttempts())
                } finally { database.close() }
            }
        } finally { context.deleteDatabase(name) }
    }
}
