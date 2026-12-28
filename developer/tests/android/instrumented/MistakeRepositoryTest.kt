package org.ielts.evo.android

import androidx.room.Room
import androidx.test.core.app.ApplicationProvider
import kotlinx.coroutines.*
import kotlinx.coroutines.flow.first
import org.ielts.evo.android.data.*
import org.ielts.evo.android.domain.*
import org.junit.Assert.*
import org.junit.Test

class MistakeRepositoryTest {
    private val app = ApplicationProvider.getApplicationContext<EvoApplication>()
    private fun exercise(block: suspend (EvoDatabase, RoomReadingRepository, RoomMistakeReviewRepository) -> Unit) = runBlocking {
        val db = Room.inMemoryDatabaseBuilder(app, EvoDatabase::class.java).build()
        try { block(db, RoomReadingRepository.create(app, db), RoomMistakeReviewRepository(db)) } finally { db.close() }
    }

    @Test fun collectionAndRetriesAreAtomicIdempotentAndIndependentOfHistory() = exercise { db, reading, mistakes ->
        val session = reading.openDraft("p1-high-01")
        val source = reading.submit(session.draft)
        val originalRows = db.readingDao().backupAttempts()
        val rows = mistakes.mistakes.first()
        assertEquals(source.asset.questions.size, rows.sumOf { it.entry.wrongQuestionIds.size })
        val id = rows.first().entry.id
        val open = mistakes.openDraft(id)
        val draft = requireNotNull(open.draft)
        assertEquals(draft, mistakes.openDraft(id).draft)
        val question = open.entry.group(open.source).questions.single()
        val answered = draft.copy(practice = draft.practice.copy(answers = mapOf(question.id to question.correctAnswers), revision = 1, durationMs = 2000))
        mistakes.saveDraft(answered)
        val result = mistakes.submit(answered)
        assertTrue(result.allCorrect); assertEquals(1L, result.sequence)
        assertEquals(result, mistakes.submit(answered))
        mistakes.saveDraft(answered)
        assertNull(mistakes.detail(id).draft)
        val second = requireNotNull(mistakes.openDraft(id).draft)
        val incorrect = mistakes.submit(second)
        assertFalse(incorrect.allCorrect); assertEquals(2L, incorrect.sequence)
        assertEquals(originalRows, db.readingDao().backupAttempts())
        reading.deleteAttempts(setOf(source.id))
        assertFalse(mistakes.detail(id).sourceAvailable)
        assertEquals(listOf(incorrect, result), mistakes.detail(id).attempts)
        val retained = RoomBackupRepository(db).capture()
        retained.validate()
        val restore = RoomBackupRestoreRepository(db)
        restore.replace(BackupSnapshot(emptyList(), emptyList(), emptyList(), emptyList()), restore.current().fingerprint)
        restore.replace(retained, restore.current().fingerprint)
        assertEquals(retained.canonical(), RoomBackupRepository(db).capture())
        assertFalse(mistakes.detail(id).sourceAvailable)
    }

    @Test fun failedCollectionRollsBackHistoryAndPreservesDraft() = exercise { db, reading, mistakes ->
        val session = reading.openDraft("p1-high-01")
        val before = RoomBackupRepository(db).capture()
        db.openHelper.writableDatabase.execSQL("CREATE TRIGGER reject_mistake BEFORE INSERT ON mistakes BEGIN SELECT RAISE(ABORT, 'injected'); END")
        try { reading.submit(session.draft); fail("Expected atomic collection rollback") } catch (_: android.database.sqlite.SQLiteException) {}
        assertEquals(before, RoomBackupRepository(db).capture())
        assertTrue(mistakes.mistakes.first().isEmpty())
        db.openHelper.writableDatabase.execSQL("DROP TRIGGER reject_mistake")
        reading.submit(session.draft)
        assertTrue(mistakes.mistakes.first().isNotEmpty())
    }

    @Test fun deletionIsIndependentAndRepeatedSourceSubmissionDoesNotResurrectMistakes() = exercise { db, reading, mistakes ->
        val session = reading.openDraft("p1-high-01")
        reading.submit(session.draft)
        val rows = mistakes.mistakes.first()
        val selected = rows.first().entry.id
        val review = requireNotNull(mistakes.openDraft(selected).draft)
        mistakes.submit(review)
        mistakes.openDraft(selected)
        val before = RoomBackupRepository(db).capture()
        mistakes.delete(selected)
        reading.submit(session.draft)
        assertFalse(mistakes.mistakes.first().any { it.entry.id == selected })
        val after = RoomBackupRepository(db).capture()
        assertEquals(before.attempts, after.attempts)
        assertEquals(before.drafts, after.drafts)
        assertTrue(after.reviewDrafts.isEmpty()); assertTrue(after.reviewAttempts.isEmpty())
        rows.drop(1).forEach { mistakes.delete(it.entry.id) }
        assertTrue(db.mistakeReviewDao().sources().isEmpty())
    }

    @Test fun failedRetrySubmissionDeletionAndRestoreKeepAllCommittedRecords() = exercise { db, reading, mistakes ->
        reading.submit(reading.openDraft("p1-high-01").draft)
        val id = mistakes.mistakes.first().first().entry.id
        val draft = requireNotNull(mistakes.openDraft(id).draft)
        val backup = RoomBackupRepository(db).capture()
        db.openHelper.writableDatabase.execSQL("CREATE TRIGGER reject_review BEFORE INSERT ON review_attempts BEGIN SELECT RAISE(ABORT, 'injected'); END")
        try { mistakes.submit(draft); fail("Expected retry rollback") } catch (_: android.database.sqlite.SQLiteException) {}
        assertEquals(backup, RoomBackupRepository(db).capture())
        db.openHelper.writableDatabase.execSQL("DROP TRIGGER reject_review")
        db.openHelper.writableDatabase.execSQL("CREATE TRIGGER reject_delete BEFORE DELETE ON mistakes BEGIN SELECT RAISE(ABORT, 'injected'); END")
        try { mistakes.delete(id); fail("Expected deletion rollback") } catch (_: android.database.sqlite.SQLiteException) {}
        assertEquals(backup, RoomBackupRepository(db).capture())
        db.openHelper.writableDatabase.execSQL("DROP TRIGGER reject_delete")
        db.openHelper.writableDatabase.execSQL("CREATE TRIGGER reject_source BEFORE INSERT ON mistake_sources BEGIN SELECT RAISE(ABORT, 'injected'); END")
        val restore = RoomBackupRestoreRepository(db)
        try { restore.replace(backup, restore.current().fingerprint); fail("Expected replacement rollback") } catch (_: android.database.sqlite.SQLiteException) {}
        assertEquals(backup, RoomBackupRepository(db).capture())
    }

    @Test fun wholeSetCollectionIsOneSourceWithDistinctPassageUnitsAndProtectedAnnotations() = exercise { db, reading, mistakes ->
        val sets = RoomReadingSetRepository.create(app, db, reading)
        val session = sets.openDraft("practice-set-01")
        val single = reading.openDraft("p1-high-01")
        val notes = RoomAnnotationRepository(db)
        notes.create(single.asset, AnnotationContent.anchor(single.asset, 0, 0, 4), "Keep", "note")
        val before = RoomBackupRepository(db).capture()
        val attempt = sets.submit(session.draft)
        val rows = mistakes.mistakes.first()
        assertEquals(1, db.mistakeReviewDao().sources().size)
        assertEquals(40, rows.sumOf { it.entry.wrongQuestionIds.size })
        assertEquals(3, rows.map { it.entry.assetId }.distinct().size)
        val group = rows.first { it.entry.unitKind == "group" }
        val opened = mistakes.openDraft(group.entry.id)
        val draft = requireNotNull(opened.draft)
        val answers = group.entry.group(group.source).questions.associate { it.id to it.correctAnswers }
        assertTrue(mistakes.submit(draft.copy(practice = draft.practice.copy(answers = answers))).allCorrect)
        reading.deleteHistory(listOf(AttemptSummary(attempt.id, session.draft.setId, session.snapshot.definition.title,
            attempt.submittedAt, attempt.correct, attempt.total, attempt.draft.durationMs, "set")))
        val after = RoomBackupRepository(db).capture()
        assertEquals(before.drafts, after.drafts); assertEquals(before.annotations, after.annotations)
        assertEquals(before.annotationVersions, after.annotationVersions)
        assertFalse(mistakes.detail(group.entry.id).sourceAvailable)
    }

    @Test fun committedReviewDraftAndResultsSurviveDatabaseReopen() = runBlocking {
        val name = "mistake-reopen.db"
        app.deleteDatabase(name)
        var db = Room.databaseBuilder(app, EvoDatabase::class.java, name).build()
        try {
            val reading = RoomReadingRepository.create(app, db)
            reading.submit(reading.openDraft("p1-high-01").draft)
            val repo = RoomMistakeReviewRepository(db)
            val entry = repo.mistakes.first().first()
            val draft = requireNotNull(repo.openDraft(entry.entry.id).draft)
            val changed = draft.copy(practice = draft.practice.copy(answers = mapOf(draft.practice.currentQuestionId to listOf("saved 😀")),
                marked = setOf(draft.practice.currentQuestionId), questionOffset = 18, passageOffset = 20, durationMs = 4321, revision = 7))
            repo.saveDraft(changed)
            db.close(); db = Room.databaseBuilder(app, EvoDatabase::class.java, name).build()
            val reopened = RoomMistakeReviewRepository(db)
            assertEquals(changed, reopened.openDraft(entry.entry.id).draft)
            val result = reopened.submit(changed)
            db.close(); db = Room.databaseBuilder(app, EvoDatabase::class.java, name).build()
            assertEquals(result, RoomMistakeReviewRepository(db).detail(entry.entry.id).attempts.single())
        } finally { db.close(); app.deleteDatabase(name) }
    }
}
