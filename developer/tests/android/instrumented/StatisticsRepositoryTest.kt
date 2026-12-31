package org.ielts.evo.android

import androidx.room.Room
import androidx.test.core.app.ApplicationProvider
import java.time.Instant
import java.time.ZoneId
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.runBlocking
import org.ielts.evo.android.data.*
import org.ielts.evo.android.domain.*
import org.junit.Assert.*
import org.junit.Test

internal fun fourteenTableFixture(): BackupSnapshot {
    val base = thirteenTableFixture()
    val at = "2026-12-31T00:00:00Z"
    val lookup = VocabularyStudyRecord("0258f74f-ed01-4a04-9e60-502942839e2a", "lookup", lookupKey = "fixture",
        startedAt = at, updatedAt = at, durationMs = 3210, revision = 2)
    val detail = lookup.copy(id = "c81b3445-a518-43c2-a983-620bb67f0d5e", kind = "saved", entryId = base.vocabulary.single().id,
        lookupKey = null, durationMs = 6789, revision = 3)
    return base.copy(vocabularyStudy = listOf(lookup, detail)).canonical().also { it.validate() }
}

class StatisticsRepositoryTest {
    private fun exercise(block: suspend (EvoDatabase) -> Unit) = runBlocking {
        val db = Room.inMemoryDatabaseBuilder(ApplicationProvider.getApplicationContext<EvoApplication>(), EvoDatabase::class.java).build()
        try { block(db) } finally { db.close() }
    }
    private suspend fun value(db: EvoDatabase) = LearningStatisticsCalculator.calculate(RoomLearningStatisticsRepository(db).facts.first(),
        StatisticsRange.ALL, Instant.parse("2026-12-31T10:00:00Z"), ZoneId.of("Asia/Shanghai"))

    @Test fun coherentSnapshotSeparatesAllCompletedAndUnfinishedCategories() = exercise { db ->
        seedBackupFixture(db, fourteenTableFixture())
        val source = RoomBackupRepository(db).capture(); val result = value(db)
        assertEquals(source.attempts.size, result.passageCount); assertEquals(source.setAttempts.size, result.setCount)
        assertEquals(source.reviewAttempts.size, result.review.count)
        assertEquals(source.dictationAttempts.size, result.dictation.count)
        assertEquals(source.dictationAttempts.sumOf { it.total }.toDouble(), result.dictation.total, 0.0)
        assertEquals(9999L, result.vocabularyDurationMs); assertEquals(2, result.vocabularyViews)
        assertEquals(source.drafts.size + source.setDrafts.size, result.unfinishedReading.count)
        assertEquals(source.reviewDrafts.size, result.unfinishedReview.count)
        assertEquals(source.dictationDrafts.size, result.unfinishedDictation.count)
        assertEquals(source, RoomBackupRepository(db).capture())
    }
    @Test fun deletingOriginalHistoryAndVocabularyOnlyRemovesTheirOwnContributions() = exercise { db ->
        seedBackupFixture(db, fourteenTableFixture())
        val source = RoomBackupRepository(db).capture(); val before = value(db)
        db.readingDao().clearAttempts(); db.readingSetDao().clearAttempts()
        val after = value(db)
        assertEquals(0, after.reading.count); assertEquals(before.review, after.review)
        assertEquals(before.dictation, after.dictation)
        val entry = db.vocabularyDao().get(source.vocabulary.single().id)!!.model()
        RoomVocabularyRepository(db).delete(entry, 0)
        val deleted = value(db)
        assertEquals(0, deleted.vocabularyCount); assertEquals(1, deleted.vocabularyViews)
        assertEquals(3210L, deleted.vocabularyDurationMs); assertEquals(before.dictation, deleted.dictation)
        RoomVocabularyStudyRepository(db).clearLookup(0)
        assertEquals(0, value(db).vocabularyViews)
        assertEquals(source.dictationAttempts, RoomBackupRepository(db).capture().dictationAttempts)
        db.mistakeReviewDao().clearEntries(); db.mistakeReviewDao().clearUnusedSources()
        assertEquals(0, value(db).review.count)
    }
    @Test fun cumulativeWritesAreIdempotentAndLateSavesCannotResurrectClearedRecords() = exercise { db ->
        val row = fourteenTableFixture().vocabularyStudy.first { it.kind == "lookup" }.copy(durationMs = 0, revision = 0)
        val repository = RoomVocabularyStudyRepository(db)
        repository.begin(row, 0); repository.begin(row, 0)
        val saved = row.copy(durationMs = 5000, revision = 1)
        repository.save(saved, 0); repository.save(saved, 0)
        repository.save(row, 0)
        assertEquals(5000L, value(db).vocabularyDurationMs); assertEquals(1, value(db).vocabularyViews)
        repository.clearLookup(0)
        assertTrue(runCatching { repository.save(saved.copy(durationMs = 6000, revision = 2), 0) }.isFailure)
        assertEquals(0, value(db).vocabularyViews)
    }
    @Test fun failedWritesAndRestorationRejectOldSessionsWithoutChangingStoredTotals() = exercise { db ->
        seedBackupFixture(db, fourteenTableFixture())
        val original = RoomBackupRepository(db).capture(); val before = value(db)
        val repository = RoomVocabularyStudyRepository(db)
        val row = original.vocabularyStudy.first()
        db.openHelper.writableDatabase.execSQL("CREATE TRIGGER reject_viewing BEFORE UPDATE ON vocabulary_study BEGIN SELECT RAISE(ABORT, 'injected'); END")
        assertTrue(runCatching { repository.save(row.copy(revision = row.revision + 1, durationMs = row.durationMs + 1000), 0) }.isFailure)
        assertEquals(original, RoomBackupRepository(db).capture()); assertEquals(before, value(db))
        db.openHelper.writableDatabase.execSQL("DROP TRIGGER reject_viewing")
        val restore = RoomBackupRestoreRepository(db)
        restore.replace(original, original.fingerprint())
        assertTrue(runCatching { repository.save(row.copy(revision = row.revision + 1), 0) }.isFailure)
        assertEquals(original, RoomBackupRepository(db).capture()); assertEquals(before, value(db))
    }
}
