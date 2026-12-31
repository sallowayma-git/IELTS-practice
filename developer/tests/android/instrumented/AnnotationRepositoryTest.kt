package org.ielts.evo.android

import android.content.Context
import androidx.room.Room
import androidx.room.testing.MigrationTestHelper
import androidx.test.core.app.ApplicationProvider
import androidx.test.platform.app.InstrumentationRegistry
import java.util.UUID
import kotlinx.coroutines.async
import kotlinx.coroutines.awaitAll
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.runBlocking
import kotlinx.serialization.encodeToString
import org.ielts.evo.android.data.*
import org.ielts.evo.android.domain.*
import org.junit.Assert.*
import org.junit.Rule
import org.junit.Test

class AnnotationRepositoryTest {
    private val context = ApplicationProvider.getApplicationContext<Context>()
    @get:Rule val migration = MigrationTestHelper(InstrumentationRegistry.getInstrumentation(), EvoDatabase::class.java)
    private fun asset() = phaseOnePack().assets.first().copy(passage = listOf(ContentBlock(text = "Repeated word. Repeated word. 😀")))

    @Test fun overlappingAnnotationsAreDurableUniqueAndRejectStaleChanges() = runBlocking {
        val name = "annotations-${UUID.randomUUID()}.db"
        var db = Room.databaseBuilder(context, EvoDatabase::class.java, name).addMigrations(EvoDatabase.MIGRATION_1_2, EvoDatabase.MIGRATION_2_3, EvoDatabase.MIGRATION_3_4, EvoDatabase.MIGRATION_4_5, EvoDatabase.MIGRATION_5_6, EvoDatabase.MIGRATION_6_7).build()
        try {
            var repo = RoomAnnotationRepository(db)
            val asset = asset()
            val version = AnnotationContent.versionId(asset)
            val anchor = AnnotationContent.anchor(asset, 0, 0, 8)
            val duplicates = coroutineScope { listOf(async { repo.create(asset, anchor, "first", "one") }, async { repo.create(asset, anchor, "first", "two") }).awaitAll() }
            assertEquals(duplicates.first(), duplicates.last())
            val first = duplicates.first()
            val overlap = repo.create(asset, AnnotationContent.anchor(asset, 0, 5, 13), "overlap", "overlap")
            val repeated = repo.create(asset, AnnotationContent.anchor(asset, 0, 15, 23), "second occurrence", "repeat")
            assertEquals(first.anchor.quote, repeated.anchor.quote)
            assertEquals(listOf(first, overlap, repeated), repo.annotations(version).first())
            val edited = repo.update(first, "edited")
            try { repo.update(first, "stale"); fail("Stale update accepted") } catch (_: IllegalArgumentException) { }
            try { repo.delete(first); fail("Stale deletion accepted") } catch (_: IllegalArgumentException) { }
            db.close()
            db = Room.databaseBuilder(context, EvoDatabase::class.java, name).addMigrations(EvoDatabase.MIGRATION_1_2, EvoDatabase.MIGRATION_2_3, EvoDatabase.MIGRATION_3_4, EvoDatabase.MIGRATION_4_5, EvoDatabase.MIGRATION_5_6, EvoDatabase.MIGRATION_6_7).build()
            repo = RoomAnnotationRepository(db)
            assertEquals(listOf(edited, overlap, repeated), repo.annotations(version).first())
            assertEquals(asset, repo.versionAsset(version))
            repo.delete(edited); repo.delete(edited)
            assertEquals(listOf(overlap, repeated), repo.annotations(version).first())
            try { repo.update(edited, "resurrection"); fail("Deleted annotation restored") } catch (_: IllegalArgumentException) { }
            assertEquals(2, repo.versions(asset.id).first().single().count)
        } finally { db.close(); context.deleteDatabase(name) }
    }

    @Test fun contentVersionsAndSubmittedHistoryRemainIndependent() = runBlocking {
        val db = Room.inMemoryDatabaseBuilder(context, EvoDatabase::class.java).build()
        try {
            val old = asset()
            val reading = RoomReadingRepository(db) { ReadingPack(1, "commit", listOf(old)) }
            val notes = RoomAnnotationRepository(db)
            val draft = reading.openDraft(old.id)
            val annotation = notes.create(draft.asset, AnnotationContent.anchor(old, 0, 0, 8), "original", "old")
            val attempt = reading.submit(draft.draft)
            assertEquals(annotation, notes.annotations(AnnotationContent.versionId(attempt.asset)).first().single())
            val edited = notes.update(annotation, "shared after submission")
            assertEquals(edited, notes.annotations(AnnotationContent.versionId(reading.openDraft(old.id).asset)).first().single())
            assertEquals(attempt, reading.attempt(attempt.id))
            val sourceChanged = old.copy(source = old.source.copy(sha256 = "b".repeat(64)))
            val renderedChanged = old.copy(passage = listOf(ContentBlock(text = "Different converted text")))
            for ((index, changed) in listOf(sourceChanged, renderedChanged).withIndex()) {
                val version = AnnotationContent.versionId(changed)
                assertTrue(notes.annotations(version).first().isEmpty())
                notes.create(changed, AnnotationContent.anchor(changed, 0, 0, 4), "new", "new-$index")
                assertEquals(changed, notes.versionAsset(version))
            }
            assertEquals(3, notes.versions(old.id).first().size)
            assertEquals(old, notes.versionAsset(annotation.versionId))
            assertEquals(attempt, reading.attempt(attempt.id))
            val unknown = old.copy(id = "must-not-persist")
            try { notes.create(unknown, AnnotationAnchor(0, 0, 8, "wrong quote"), "bad", "bad"); fail("Invalid quote accepted") } catch (_: IllegalArgumentException) { }
            assertTrue(notes.versions(unknown.id).first().isEmpty())
            // A failed insert rolls back the new version snapshot too.
            try { notes.create(unknown, AnnotationContent.anchor(unknown, 0, 0, 4), "collision", annotation.id); fail("ID collision accepted") } catch (_: android.database.sqlite.SQLiteConstraintException) { }
            assertTrue(notes.versions(unknown.id).first().isEmpty())
        } finally { db.close() }
    }

    @Test fun migrationFromExportedVersionOnePreservesEveryExistingColumn() = runBlocking {
        val name = "migration-${UUID.randomUUID()}.db"
        val asset = asset()
        val draft = Draft("old-draft", asset.id, "2026-12-19T00:00:00Z", answers = mapOf("q1" to listOf("viii")),
            marked = setOf("q1"), pane = "questions", passageIndex = 2, passageOffset = 40, durationMs = 12345, revision = 7)
        val attempt = Attempt("old-attempt", draft.copy(id = "old-attempt"), "2026-12-19T01:00:00Z", asset, ReadingScorer.score(asset, draft.answers))
        val draftJson = EvoJson.encodeToString(draft)
        val assetJson = EvoJson.encodeToString(asset)
        val attemptJson = EvoJson.encodeToString(attempt)
        migration.createDatabase(name, 1).apply {
            execSQL("INSERT INTO drafts VALUES (?, ?, ?, ?, ?, ?)", arrayOf(asset.id, draft.id, draft.revision, draft.startedAt, draftJson, assetJson))
            execSQL("INSERT INTO attempts VALUES (?, ?, ?, ?, ?, ?, ?, ?)", arrayOf(attempt.id, asset.id, asset.title, attempt.submittedAt, attempt.score.correct, attempt.score.total, draft.durationMs, attemptJson))
            close()
        }
        migration.runMigrationsAndValidate(name, 2, true, EvoDatabase.MIGRATION_1_2).close()
        val db = Room.databaseBuilder(context, EvoDatabase::class.java, name).addMigrations(EvoDatabase.MIGRATION_1_2, EvoDatabase.MIGRATION_2_3, EvoDatabase.MIGRATION_3_4, EvoDatabase.MIGRATION_4_5, EvoDatabase.MIGRATION_5_6, EvoDatabase.MIGRATION_6_7).build()
        try {
            assertEquals(DraftEntity(asset.id, draft.id, draft.revision, draft.startedAt, draftJson, assetJson), db.readingDao().draft(asset.id))
            assertEquals(AttemptEntity(attempt.id, asset.id, asset.title, attempt.submittedAt, attempt.score.correct, attempt.score.total, draft.durationMs, attemptJson), db.readingDao().attempt(attempt.id))
            val reading = RoomReadingRepository(db) { ReadingPack(1, "commit", listOf(asset)) }
            assertEquals(PracticeSession(asset, draft), reading.openDraft(asset.id))
            assertEquals(attempt, reading.attempt(attempt.id))
            val notes = RoomAnnotationRepository(db)
            assertTrue(notes.versions(asset.id).first().isEmpty())
            notes.create(asset, AnnotationContent.anchor(asset, 0, 0, 8), "after migration", "new")
            assertEquals(1, notes.annotations(AnnotationContent.versionId(asset)).first().size)
            assertEquals(attempt, reading.attempt(attempt.id))
        } finally { db.close(); context.deleteDatabase(name) }
    }
}
