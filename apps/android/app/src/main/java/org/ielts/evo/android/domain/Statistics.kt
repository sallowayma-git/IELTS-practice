package org.ielts.evo.android.domain

import java.time.Instant
import java.time.LocalDate
import java.time.ZoneId
import java.util.UUID
import kotlinx.serialization.Serializable

enum class StatisticsRange(val days: Long?) { ALL(null), SEVEN_DAYS(7), THIRTY_DAYS(30) }

@Serializable
data class VocabularyStudyRecord(val id: String, val kind: String, val entryId: String? = null,
    val lookupKey: String? = null, val startedAt: String, val updatedAt: String,
    val durationMs: Long = 0, val revision: Long = 0) {
    fun validate() {
        require(UUID.fromString(id).toString() == id)
        require(durationMs >= 0 && revision >= 0 && Instant.parse(updatedAt) >= Instant.parse(startedAt))
        when (kind) {
            "lookup" -> require(entryId == null && !lookupKey.isNullOrBlank() && lookupKey == VocabularyText.word(lookupKey))
            "saved" -> require(lookupKey == null && entryId != null && UUID.fromString(entryId).toString() == entryId)
            else -> error("Unknown vocabulary viewing source")
        }
    }
}

/** A projection of stored scores, not a new scoring result. Identity is (kind, id). */
data class StatisticsAttempt(val kind: String, val id: String, val submittedAt: String,
    val correct: Double, val total: Double, val durationMs: Long)
data class StatisticsCollection(val id: String, val createdAt: String)
data class UnfinishedStatistics(val count: Int = 0, val durationMs: Long = 0)
data class StatisticsFacts(val attempts: List<StatisticsAttempt> = emptyList(),
    val vocabulary: List<StatisticsCollection> = emptyList(), val vocabularyStudy: List<VocabularyStudyRecord> = emptyList(),
    val unfinishedReading: UnfinishedStatistics = UnfinishedStatistics(),
    val unfinishedReview: UnfinishedStatistics = UnfinishedStatistics(),
    val unfinishedDictation: UnfinishedStatistics = UnfinishedStatistics())

data class PracticeStatistics(val count: Int = 0, val durationMs: Long = 0,
    val correct: Double = 0.0, val total: Double = 0.0) {
    val accuracy: Double? get() = if (total > 0) correct / total else null
}
data class LearningStatistics(val range: StatisticsRange, val zone: String,
    val firstDate: LocalDate?, val lastDate: LocalDate,
    val reading: PracticeStatistics, val passageCount: Int, val setCount: Int,
    val review: PracticeStatistics, val dictation: PracticeStatistics,
    val vocabularyCount: Int, val vocabularyViews: Int, val vocabularyDurationMs: Long,
    val unfinishedReading: UnfinishedStatistics, val unfinishedReview: UnfinishedStatistics,
    val unfinishedDictation: UnfinishedStatistics, val lookupRecordCount: Int) {
    val durationMs: Long get() = listOf(reading.durationMs, review.durationMs, dictation.durationMs,
        vocabularyDurationMs).fold(0L, Math::addExact)
}

object LearningStatisticsCalculator {
    fun calculate(facts: StatisticsFacts, range: StatisticsRange, now: Instant, zone: ZoneId): LearningStatistics {
        val today = now.atZone(zone).toLocalDate()
        val first = range.days?.let { today.minusDays(it - 1) }
        val start = first?.atStartOfDay(zone)?.toInstant()
        val end = today.plusDays(1).atStartOfDay(zone).toInstant()
        fun includes(value: String): Boolean = Instant.parse(value).let { start == null || (it >= start && it < end) }
        // Deduplicate identical deliveries of one database projection, never distinct attempts.
        val attempts = facts.attempts.groupBy { it.kind to it.id }.values.map { rows ->
            require(rows.all { it == rows.first() }) { "Conflicting stored statistics identity" }
            rows.first().also {
                require(it.kind in setOf("passage", "set", "review", "dictation") && it.id.isNotBlank())
                require(it.correct.isFinite() && it.total.isFinite() && it.correct >= 0 && it.total >= it.correct && it.durationMs >= 0)
            }
        }.filter { includes(it.submittedAt) }
        fun aggregate(kinds: Set<String>): PracticeStatistics {
            val rows = attempts.filter { it.kind in kinds }
            return PracticeStatistics(rows.size, rows.fold(0L) { sum, r -> Math.addExact(sum, r.durationMs) },
                rows.sumOf { it.correct }, rows.sumOf { it.total })
        }
        val collections = facts.vocabulary.groupBy { it.id }.values.map { rows ->
            require(rows.all { it == rows.first() }); rows.first()
        }
        val study = facts.vocabularyStudy.groupBy { it.id }.values.map { rows ->
            require(rows.all { it == rows.first() }); rows.first().also { it.validate() }
        }
        val selected = study.filter { includes(it.updatedAt) }
        return LearningStatistics(range, zone.id, first, today,
            aggregate(setOf("passage", "set")), attempts.count { it.kind == "passage" }, attempts.count { it.kind == "set" },
            aggregate(setOf("review")), aggregate(setOf("dictation")), collections.count { includes(it.createdAt) },
            selected.size, selected.fold(0L) { sum, r -> Math.addExact(sum, r.durationMs) },
            facts.unfinishedReading, facts.unfinishedReview, facts.unfinishedDictation, study.count { it.kind == "lookup" })
    }
}
