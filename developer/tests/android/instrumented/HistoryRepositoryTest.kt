package org.ielts.evo.android

import android.content.Context
import androidx.room.Room
import androidx.room.withTransaction
import androidx.test.core.app.ApplicationProvider
import java.util.UUID
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.runBlocking
import kotlinx.serialization.encodeToString
import org.ielts.evo.android.data.*
import org.ielts.evo.android.domain.*
import org.junit.Assert.*
import org.junit.Test

class HistoryRepositoryTest {
    private val context = ApplicationProvider.getApplicationContext<Context>()

    @Test fun deletionPreservesOtherHistoryDraftsAndVersionedAnnotationsAcrossReopen() = runBlocking {
        val name = "history-${UUID.randomUUID()}.db"
        var db = Room.databaseBuilder(context, EvoDatabase::class.java, name).build()
        try {
            val pack = phaseOnePack()
            val original = RoomReadingRepository(db) { pack }
            val session = original.openDraft("p1-high-24")
            val removed = original.submit(session.draft.copy(answers = mapOf("q1" to listOf("FALSE")), revision = 1))
            val other = original.openDraft("p2-high-235").let { original.submit(it.draft) }
            val notes = RoomAnnotationRepository(db)
            val note = notes.create(session.asset, AnnotationContent.anchor(session.asset, 0, 0, 4), "old-version note", "history-note")
            val versionRow = db.annotationDao().version(note.versionId)
            val changed = changedRubber(session.asset)
            val newPack = pack.copy(assets = pack.assets.map { if (it.id == changed.id) changed else it })
            var repo = RoomReadingRepository(db) { newPack }
            val next = repo.openDraft(changed.id)
            val draft = next.draft.copy(answers = mapOf("q1" to listOf("TRUE")), marked = setOf("q1"), revision = 2)
            repo.saveDraft(draft)
            val draftRow = db.readingDao().draft(changed.id)
            assertEquals(1, repo.deleteAttempts(setOf(removed.id)))
            // Stale operations must neither resurrect the attempt nor touch the new draft.
            try { repo.saveDraft(removed.draft); fail("Stale save must be rejected") } catch (_: IllegalArgumentException) { }
            try { repo.submit(removed.draft); fail("Stale submission must be rejected") } catch (_: IllegalArgumentException) { }
            assertNull(db.readingDao().attempt(removed.id))
            assertEquals(draftRow, db.readingDao().draft(changed.id))
            db.close()
            db = Room.databaseBuilder(context, EvoDatabase::class.java, name).build()
            repo = RoomReadingRepository(db) { newPack }
            assertEquals(listOf(other.id), repo.history.first().map { it.id })
            assertEquals(other, repo.attempt(other.id))
            assertEquals(draftRow, db.readingDao().draft(changed.id))
            assertEquals(PracticeSession(changed, draft), repo.openDraft(changed.id))
            val reopenedNotes = RoomAnnotationRepository(db)
            assertEquals(listOf(note), reopenedNotes.annotations(note.versionId).first())
            assertEquals(versionRow, db.annotationDao().version(note.versionId))
            assertEquals(session.asset, reopenedNotes.versionAsset(note.versionId))
            assertEquals(2, db.openHelper.readableDatabase.version)
        } finally { db.close(); context.deleteDatabase(name) }
    }

    @Test fun emptyMissingAndRepeatedDeletionAreIdempotent() = runBlocking {
        val db = Room.inMemoryDatabaseBuilder(context, EvoDatabase::class.java).build()
        try {
            val repo = RoomReadingRepository.create(context, db)
            val first = repo.openDraft("p1-high-24").let { repo.submit(it.draft) }
            val second = repo.openDraft("p2-high-235").let { repo.submit(it.draft) }
            assertEquals(0, repo.deleteAttempts(emptySet()))
            assertEquals(0, repo.deleteAttempts(setOf("missing")))
            assertEquals(2, repo.history.first().size)
            assertEquals(2, repo.deleteAttempts(setOf(first.id, second.id, "missing")))
            assertEquals(0, repo.deleteAttempts(setOf(first.id, second.id)))
            assertTrue(repo.history.first().isEmpty())
        } finally { db.close() }
    }

    private suspend fun bulk(db: EvoDatabase): Pair<RoomReadingRepository, Set<String>> {
        val repo = RoomReadingRepository.create(context, db)
        val attempt = repo.openDraft("p1-high-24").let { repo.submit(it.draft) }
        val template = db.readingDao().attempt(attempt.id)!!
        val ids = (0..900).map { "bulk-$it" }.toSet()
        db.withTransaction {
            ids.forEach { id -> db.readingDao().insertAttempt(template.copy(id = id,
                attemptJson = EvoJson.encodeToString(attempt.copy(id = id, draft = attempt.draft.copy(id = id))))) }
        }
        return repo to ids
    }

    @Test fun largeDeletionSpansBatchesWithoutRemovingUnselectedHistory() = runBlocking {
        val db = Room.inMemoryDatabaseBuilder(context, EvoDatabase::class.java).build()
        try {
            val (repo, ids) = bulk(db)
            assertEquals(901, repo.deleteAttempts(ids))
            assertEquals(1, repo.history.first().size)
            assertFalse(repo.history.first().single().id in ids)
        } finally { db.close() }
    }

    @Test fun failureInLaterBatchRollsBackEveryEarlierDeletion() = runBlocking {
        val db = Room.inMemoryDatabaseBuilder(context, EvoDatabase::class.java).build()
        try {
            val (repo, ids) = bulk(db)
            val before = repo.history.first()
            db.openHelper.writableDatabase.execSQL("CREATE TRIGGER fail_delete BEFORE DELETE ON attempts WHEN OLD.id = 'bulk-900' BEGIN SELECT RAISE(ABORT, 'simulated disk failure'); END")
            try { repo.deleteAttempts(ids); fail("Deletion must fail") } catch (_: android.database.sqlite.SQLiteException) { }
            assertEquals(before, repo.history.first())
            db.openHelper.writableDatabase.execSQL("DROP TRIGGER fail_delete")
            assertEquals(901, repo.deleteAttempts(ids))
            assertEquals(1, repo.history.first().size)
        } finally { db.close() }
    }
}
