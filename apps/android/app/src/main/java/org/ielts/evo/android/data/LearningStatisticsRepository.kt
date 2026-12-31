package org.ielts.evo.android.data

import androidx.room.Dao
import androidx.room.Query
import androidx.room.withTransaction
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.map
import org.ielts.evo.android.domain.*

@Dao
interface LearningStatisticsDao {
    @Query("SELECT 'passage' AS kind, id, submittedAt, correct, total, durationMs FROM attempts UNION ALL SELECT 'set' AS kind, id, submittedAt, correct, total, durationMs FROM set_attempts UNION ALL SELECT 'review' AS kind, id, submittedAt, correct, total, durationMs FROM review_attempts UNION ALL SELECT 'dictation' AS kind, id, submittedAt, correct, total, durationMs FROM dictation_attempts ORDER BY kind, id")
    suspend fun attempts(): List<StatisticsAttempt>
    @Query("SELECT id, createdAt FROM vocabulary_entries ORDER BY id") suspend fun collections(): List<StatisticsCollection>
    @Query("SELECT draftJson FROM drafts ORDER BY assetId") suspend fun passageDrafts(): List<String>
    @Query("SELECT draftJson FROM set_drafts ORDER BY setId") suspend fun setDrafts(): List<String>
    @Query("SELECT draftJson FROM review_drafts ORDER BY mistakeId") suspend fun reviewDrafts(): List<String>
    @Query("SELECT draftJson FROM dictation_drafts ORDER BY id") suspend fun dictationDrafts(): List<String>
}

interface LearningStatisticsRepository { val facts: Flow<StatisticsFacts> }

class RoomLearningStatisticsRepository(private val database: EvoDatabase) : LearningStatisticsRepository {
    private val dao = database.learningStatisticsDao()
    override val facts = database.invalidationTracker.createFlow("attempts", "set_attempts", "review_attempts", "dictation_attempts",
        "drafts", "set_drafts", "review_drafts", "dictation_drafts", "vocabulary_entries", "vocabulary_study").map {
        database.withTransaction {
            fun pending(durations: List<Long>) = UnfinishedStatistics(durations.size, durations.fold(0L) { sum, duration ->
                require(duration >= 0); Math.addExact(sum, duration)
            })
            StatisticsFacts(dao.attempts(), dao.collections(), database.vocabularyStudyDao().records().map { row -> row.model() },
                pending(dao.passageDrafts().map { raw -> EvoJson.decodeFromString<Draft>(raw).durationMs } +
                    dao.setDrafts().map { raw -> EvoJson.decodeFromString<SetDraft>(raw).durationMs }),
                pending(dao.reviewDrafts().map { raw -> EvoJson.decodeFromString<MistakeReviewDraft>(raw).practice.durationMs }),
                pending(dao.dictationDrafts().map { raw -> EvoJson.decodeFromString<DictationDraft>(raw).durationMs }))
        }
    }
}
