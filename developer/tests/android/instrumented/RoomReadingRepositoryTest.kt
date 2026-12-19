package org.ielts.evo.android

import android.content.Context
import androidx.room.Room
import androidx.test.core.app.ApplicationProvider
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.async
import kotlinx.coroutines.awaitAll
import kotlinx.coroutines.coroutineScope
import org.ielts.evo.android.data.*
import org.ielts.evo.android.domain.*
import org.junit.Assert.*
import org.junit.Test
import java.util.UUID

class RoomReadingRepositoryTest {
    private val context = ApplicationProvider.getApplicationContext<Context>()
    private fun repository(db: EvoDatabase) = RoomReadingRepository.create(context, db)

    @Test fun draftsSurviveDatabaseReopenAndStaleWrites() = runBlocking {
        val name = "repository-test-${UUID.randomUUID()}.db"
        var db = Room.databaseBuilder(context, EvoDatabase::class.java, name).build()
        try {
            var repo = repository(db)
            val session = repo.openDraft("p1-high-24")
            val saved = session.draft.copy(answers = mapOf("q1" to listOf("FALSE")), marked = setOf("q1"),
                durationMs = 7000, passageIndex = 3, passageOffset = 25, revision = 2)
            repo.saveDraft(saved)
            repo.saveDraft(session.draft.copy(revision = 1))
            assertEquals(saved, repo.openDraft(session.asset.id).draft)
            db.close()
            db = Room.databaseBuilder(context, EvoDatabase::class.java, name).build()
            repo = repository(db)
            assertEquals(saved, repo.openDraft(session.asset.id).draft)
            assertEquals(1, repo.drafts.first().size)
        } finally { db.close(); context.deleteDatabase(name) }
    }

    @Test fun submissionIsAtomicIdempotentAndRetainsAssetSnapshot() = runBlocking {
        val db = Room.inMemoryDatabaseBuilder(context, EvoDatabase::class.java).build()
        try {
            val repo = repository(db)
            val session = repo.openDraft("p1-high-24")
            val draft = session.draft.copy(answers = mapOf("q1" to listOf("FALSE")), revision = 1)
            repo.saveDraft(draft)
            val submitted = coroutineScope { listOf(async { repo.submit(draft) }, async { repo.submit(draft) }).awaitAll() }
            val attempt = submitted.first()
            assertEquals(attempt, submitted.last())
            assertEquals(1.0, attempt.score.correct, 0.0)
            assertEquals(attempt, repo.submit(draft))
            assertEquals(1, repo.history.first().size)
            assertTrue(repo.drafts.first().isEmpty())
            repo.saveDraft(draft.copy(revision = 9))
            assertTrue(repo.drafts.first().isEmpty())
            assertEquals(session.asset, repo.attempt(attempt.id).asset)
            assertNotEquals(draft.id, repo.openDraft(session.asset.id).draft.id)
            assertEquals(1, repo.history.first().size)
        } finally { db.close() }
    }

    @Test fun rejectedSubmissionLeavesDraftAndDoesNotCreateHistory() = runBlocking {
        val db = Room.inMemoryDatabaseBuilder(context, EvoDatabase::class.java).build()
        try {
            val repo = repository(db)
            val session = repo.openDraft("p1-high-24")
            val invalid = session.draft.copy(answers = mapOf("unknown-question" to listOf("A")))
            try { repo.submit(invalid); fail("Invalid answers must fail") } catch (_: IllegalArgumentException) { }
            assertEquals(session.draft, repo.openDraft(session.asset.id).draft)
            assertTrue(repo.history.first().isEmpty())
        } finally { db.close() }
    }

    @Test fun contentReplacementKeepsDraftAndAttemptSnapshotsAcrossReopen() = runBlocking {
        val name = "content-update-${UUID.randomUUID()}.db"
        var db = Room.databaseBuilder(context, EvoDatabase::class.java, name).build()
        try {
            val original = phaseOnePack()
            val oldRepo = RoomReadingRepository(db) { original }
            val first = oldRepo.openDraft("p1-high-24")
            val history = oldRepo.submit(first.draft.copy(answers = mapOf("q1" to listOf("FALSE")), revision = 1))
            val session = oldRepo.openDraft("p1-high-24")
            val saved = session.draft.copy(answers = mapOf("q1" to listOf("FALSE")), marked = setOf("q1"),
                currentQuestionId = "q8", pane = "questions", passageIndex = 2, passageOffset = 30,
                questionIndex = 5, questionOffset = 12, durationMs = 12500, revision = 2)
            oldRepo.saveDraft(saved)
            db.close()
            db = Room.databaseBuilder(context, EvoDatabase::class.java, name).build()
            val expanded = repository(db).assets()
            assertEquals(12, expanded.size)
            val changed = changedRubber(expanded.single { it.id == "p1-high-24" })
            val updated = RoomReadingRepository(db) { original.copy(assets = expanded.map { if (it.id == changed.id) changed else it }) }
            assertEquals(changed, updated.assets().single { it.id == changed.id })
            val resumed = updated.openDraft(changed.id)
            assertEquals(saved, resumed.draft)
            assertEquals(session.asset, resumed.asset)
            assertEquals(history, updated.attempt(history.id))
            assertEquals(1.0, updated.submit(resumed.draft).score.correct, 0.0)
            assertEquals(history, updated.attempt(history.id))
            val next = updated.openDraft(changed.id)
            assertEquals(changed, next.asset)
            assertNotEquals(saved.id, next.draft.id)
            val wrongUnderNewKey = updated.submit(next.draft.copy(answers = saved.answers, revision = 1))
            assertEquals(0.0, wrongUnderNewKey.score.correct, 0.0)
            assertEquals(changed.source, wrongUnderNewKey.asset.source)
        } finally { db.close(); context.deleteDatabase(name) }
    }
}
