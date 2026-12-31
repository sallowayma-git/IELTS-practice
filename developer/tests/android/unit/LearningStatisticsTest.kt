package org.ielts.evo.android

import java.time.Instant
import java.time.ZoneId
import org.ielts.evo.android.domain.*
import org.junit.Assert.*
import org.junit.Test

class LearningStatisticsTest {
    private val now = Instant.parse("2026-12-31T10:00:00Z")
    private val zone = ZoneId.of("Asia/Shanghai")
    private val at = "2026-12-31T09:00:00Z"
    private fun result(facts: StatisticsFacts, range: StatisticsRange = StatisticsRange.ALL) =
        LearningStatisticsCalculator.calculate(facts, range, now, zone)
    private fun viewing() = VocabularyStudyRecord("e44e8dca-d05a-4baf-9011-3e542903fa70", "lookup",
        lookupKey = "word", startedAt = at, updatedAt = at, durationMs = 5000, revision = 1)

    @Test fun emptyHasNoAccuracyAndNoInventedVocabularyTime() {
        val value = result(StatisticsFacts())
        assertNull(value.reading.accuracy); assertNull(value.review.accuracy); assertNull(value.dictation.accuracy)
        assertEquals(0L, value.durationMs); assertEquals(0, value.vocabularyViews)
        assertNull(value.firstDate)
    }
    @Test fun storedScoresAreWeightedAndWholeSetsCountOnceDespiteSamePassageId() {
        val passage = StatisticsAttempt("passage", "same", at, 1.0, 2.0, 1000)
        val set = StatisticsAttempt("set", "same", at, 30.0, 40.0, 2000)
        val value = result(StatisticsFacts(attempts = listOf(passage, set, passage)))
        assertEquals(2, value.reading.count); assertEquals(1, value.passageCount); assertEquals(1, value.setCount)
        assertEquals(3000L, value.reading.durationMs)
        assertEquals(31.0 / 42.0, value.reading.accuracy!!, 0.000001)
    }
    @Test fun newRetriesCountButUnfinishedActivityNeverEntersCompletedTotals() {
        val review = StatisticsAttempt("review", "one", at, 0.0, 2.0, 1000)
        val facts = StatisticsFacts(attempts = listOf(review, review.copy(id = "two", correct = 2.0)),
            unfinishedReview = UnfinishedStatistics(1, 4000), unfinishedDictation = UnfinishedStatistics(2, 5000))
        val value = result(facts)
        assertEquals(2, value.review.count); assertEquals(0.5, value.review.accuracy!!, 0.0)
        assertEquals(2000L, value.durationMs); assertEquals(5000L, value.unfinishedDictation.durationMs)
        assertNull(value.dictation.accuracy)
    }
    @Test fun recentPeriodsIncludeTodayWithHalfOpenLocalMidnightBoundaries() {
        val first = StatisticsAttempt("passage", "one", "2026-12-24T16:00:00Z", 1.0, 1.0, 1000)
        val facts = StatisticsFacts(attempts = listOf(first, first.copy(id = "before", submittedAt = "2026-12-24T15:59:59.999Z"),
            first.copy(id = "tomorrow", submittedAt = "2026-12-31T16:00:00Z")))
        assertEquals(1, result(facts, StatisticsRange.SEVEN_DAYS).reading.count)
        assertEquals(2, result(facts, StatisticsRange.THIRTY_DAYS).reading.count)
        assertEquals(3, result(facts).reading.count)
        assertEquals("2026-12-25", result(facts, StatisticsRange.SEVEN_DAYS).firstDate.toString())
    }
    @Test fun changedTimeZoneAndDstUseCalendarDatesNotFixedHours() {
        val fact = StatisticsAttempt("dictation", "one", "2026-10-26T04:00:00Z", 1.0, 2.0, 6000)
        val current = Instant.parse("2026-11-01T17:00:00Z")
        val eastern = LearningStatisticsCalculator.calculate(StatisticsFacts(attempts = listOf(fact)), StatisticsRange.SEVEN_DAYS,
            current, ZoneId.of("America/New_York"))
        val pacific = LearningStatisticsCalculator.calculate(StatisticsFacts(attempts = listOf(fact)), StatisticsRange.SEVEN_DAYS,
            current, ZoneId.of("America/Los_Angeles"))
        assertEquals(1, eastern.dictation.count); assertEquals(0, pacific.dictation.count)
    }
    @Test fun collectionDatesAndViewingDatesAreIndependentAndDeletionRecomputes() {
        val view = viewing().copy(startedAt = "2026-01-01T00:00:00Z")
        val collection = StatisticsCollection("saved", "2026-01-01T00:00:00Z")
        val facts = StatisticsFacts(vocabulary = listOf(collection, collection), vocabularyStudy = listOf(view, view))
        assertEquals(1, result(facts).vocabularyCount)
        val recent = result(facts, StatisticsRange.SEVEN_DAYS)
        assertEquals(0, recent.vocabularyCount); assertEquals(1, recent.vocabularyViews); assertEquals(5000L, recent.durationMs)
        assertEquals(0L, result(facts.copy(vocabularyStudy = emptyList())).durationMs)
        assertEquals(result(facts), result(facts.copy()))
    }
    @Test fun inconsistentDuplicatesAndInvalidViewingSourcesAreRejected() {
        val attempt = StatisticsAttempt("review", "one", at, 1.0, 1.0, 0)
        assertTrue(runCatching { result(StatisticsFacts(attempts = listOf(attempt, attempt.copy(correct = 0.0)))) }.isFailure)
        assertTrue(runCatching { viewing().copy(kind = "saved").validate() }.isFailure)
        assertTrue(runCatching { viewing().copy(lookupKey = " WORD ").validate() }.isFailure)
        assertTrue(runCatching { viewing().copy(updatedAt = "2020-01-01T00:00:00Z").validate() }.isFailure)
    }
    @Test fun formatFiveFingerprintKeepsOriginalBytesAndCannotHideNewTiming() {
        val empty = BackupSnapshot(emptyList(), emptyList(), emptyList(), emptyList())
        val original = "{\"drafts\":[],\"attempts\":[],\"annotationVersions\":[],\"annotations\":[],\"setDrafts\":[],\"setAttempts\":[],\"mistakeSources\":[],\"mistakes\":[],\"reviewDrafts\":[],\"reviewAttempts\":[],\"vocabulary\":[],\"dictationDrafts\":[],\"dictationAttempts\":[]}"
        assertEquals(BackupArchive.sha256(original.toByteArray()), empty.version5Fingerprint())
        assertEquals(empty.version5Fingerprint(), empty.localState().forVersion(5))
        assertEquals(empty.fingerprint(), empty.localState().forVersion(6))
        val recorded = empty.copy(vocabularyStudy = listOf(viewing()))
        recorded.validate()
        for (version in 1..5) assertNull(recorded.localState().forVersion(version))
        assertNotEquals(empty.fingerprint(), recorded.fingerprint())
        assertEquals(1, recorded.counts().vocabularyStudy)
    }
}
