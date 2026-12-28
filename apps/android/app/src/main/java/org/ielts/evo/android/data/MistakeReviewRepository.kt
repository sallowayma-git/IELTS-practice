package org.ielts.evo.android.data

import androidx.room.*
import androidx.sqlite.db.SupportSQLiteDatabase
import java.time.Instant
import java.util.UUID
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.map
import kotlinx.serialization.encodeToString
import org.ielts.evo.android.domain.*

@Entity(tableName = "mistake_sources")
data class MistakeSourceEntity(@PrimaryKey val id: String, val snapshotJson: String)

@Entity(tableName = "mistakes", foreignKeys = [ForeignKey(entity = MistakeSourceEntity::class,
    parentColumns = ["id"], childColumns = ["sourceId"], onDelete = ForeignKey.RESTRICT)], indices = [Index("sourceId")])
data class MistakeEntity(@PrimaryKey val id: String, val sourceId: String, val entryJson: String)

@Entity(tableName = "review_drafts", foreignKeys = [ForeignKey(entity = MistakeEntity::class,
    parentColumns = ["id"], childColumns = ["mistakeId"], onDelete = ForeignKey.CASCADE)], indices = [Index(value = ["draftId"], unique = true)])
data class ReviewDraftEntity(@PrimaryKey val mistakeId: String, val draftId: String, val revision: Long,
    val updatedAt: String, val draftJson: String)

@Entity(tableName = "review_attempts", foreignKeys = [ForeignKey(entity = MistakeEntity::class,
    parentColumns = ["id"], childColumns = ["mistakeId"], onDelete = ForeignKey.CASCADE)],
    indices = [Index(value = ["mistakeId", "sequence"], unique = true)])
data class ReviewAttemptEntity(@PrimaryKey val id: String, val mistakeId: String, val sequence: Long,
    val submittedAt: String, val correct: Double, val total: Double, val durationMs: Long, val attemptJson: String)

data class MistakeSummaryRow(val entryJson: String, val snapshotJson: String, val reviewCount: Int,
    val latestJson: String?, val hasDraft: Boolean)
data class MistakeSummary(val entry: MistakeEntry, val source: MistakeSourceSnapshot, val reviewCount: Int,
    val latest: MistakeReviewAttempt?, val hasDraft: Boolean)
data class MistakeDetail(val entry: MistakeEntry, val source: MistakeSourceSnapshot,
    val draft: MistakeReviewDraft?, val attempts: List<MistakeReviewAttempt>, val sourceAvailable: Boolean)

@Dao
interface MistakeReviewDao {
    @Query("SELECT m.entryJson, s.snapshotJson, (SELECT COUNT(*) FROM review_attempts r WHERE r.mistakeId = m.id) AS reviewCount, (SELECT attemptJson FROM review_attempts r WHERE r.mistakeId = m.id ORDER BY sequence DESC LIMIT 1) AS latestJson, EXISTS(SELECT 1 FROM review_drafts d WHERE d.mistakeId = m.id) AS hasDraft FROM mistakes m JOIN mistake_sources s ON s.id = m.sourceId")
    fun summaries(): Flow<List<MistakeSummaryRow>>
    @Query("SELECT * FROM mistake_sources ORDER BY id") suspend fun sources(): List<MistakeSourceEntity>
    @Query("SELECT * FROM mistakes ORDER BY id") suspend fun entries(): List<MistakeEntity>
    @Query("SELECT * FROM review_drafts ORDER BY mistakeId") suspend fun drafts(): List<ReviewDraftEntity>
    @Query("SELECT * FROM review_attempts ORDER BY id") suspend fun attempts(): List<ReviewAttemptEntity>
    @Query("SELECT * FROM mistake_sources WHERE id = :id") suspend fun source(id: String): MistakeSourceEntity?
    @Query("SELECT * FROM mistakes WHERE id = :id") suspend fun entry(id: String): MistakeEntity?
    @Query("SELECT * FROM review_drafts WHERE mistakeId = :id") suspend fun draft(id: String): ReviewDraftEntity?
    @Query("SELECT * FROM review_attempts WHERE id = :id") suspend fun attempt(id: String): ReviewAttemptEntity?
    @Query("SELECT * FROM review_attempts WHERE mistakeId = :id ORDER BY sequence DESC") suspend fun reviews(id: String): List<ReviewAttemptEntity>
    @Insert(onConflict = OnConflictStrategy.ABORT) suspend fun insertSource(row: MistakeSourceEntity)
    @Insert(onConflict = OnConflictStrategy.ABORT) suspend fun insertEntry(row: MistakeEntity)
    @Insert(onConflict = OnConflictStrategy.ABORT) suspend fun insertDraft(row: ReviewDraftEntity)
    @Insert(onConflict = OnConflictStrategy.ABORT) suspend fun insertAttempt(row: ReviewAttemptEntity)
    @Query("UPDATE review_drafts SET draftJson = :json, revision = :revision, updatedAt = :updatedAt WHERE mistakeId = :mistakeId AND draftId = :id AND revision <= :revision")
    suspend fun updateDraft(mistakeId: String, id: String, revision: Long, updatedAt: String, json: String): Int
    @Query("DELETE FROM review_drafts WHERE draftId = :id") suspend fun removeDraft(id: String)
    @Query("DELETE FROM mistakes WHERE id = :id") suspend fun deleteEntry(id: String): Int
    @Query("DELETE FROM mistake_sources WHERE NOT EXISTS (SELECT 1 FROM mistakes WHERE sourceId = mistake_sources.id)") suspend fun clearUnusedSources()
    @Query("DELETE FROM review_attempts") suspend fun clearAttempts()
    @Query("DELETE FROM review_drafts") suspend fun clearDrafts()
    @Query("DELETE FROM mistakes") suspend fun clearEntries()
    @Query("DELETE FROM mistake_sources") suspend fun clearSources()
}

interface MistakeReviewRepository {
    val mistakes: Flow<List<MistakeSummary>>
    suspend fun detail(id: String): MistakeDetail
    suspend fun openDraft(id: String): MistakeDetail
    suspend fun saveDraft(draft: MistakeReviewDraft)
    suspend fun submit(draft: MistakeReviewDraft): MistakeReviewAttempt
    suspend fun delete(id: String)
}

class RoomMistakeReviewRepository(private val database: EvoDatabase) : MistakeReviewRepository {
    private val dao = database.mistakeReviewDao()
    override val mistakes = dao.summaries().map { rows -> rows.map {
        MistakeSummary(EvoJson.decodeFromString(it.entryJson), EvoJson.decodeFromString(it.snapshotJson),
            it.reviewCount, it.latestJson?.let { raw -> EvoJson.decodeFromString<MistakeReviewAttempt>(raw) }, it.hasDraft)
    }.sortedWith(compareByDescending<MistakeSummary> { Instant.parse(it.source.submittedAt) }.thenBy { it.entry.id }) }

    override suspend fun detail(id: String): MistakeDetail = database.withTransaction {
        val row = requireNotNull(dao.entry(id)) { "Mistake was deleted; reopen the list" }
        val entry = EvoJson.decodeFromString<MistakeEntry>(row.entryJson)
        val source = EvoJson.decodeFromString<MistakeSourceSnapshot>(requireNotNull(dao.source(row.sourceId)).snapshotJson)
        val available = if (source.kind == "passage") database.readingDao().attempt(source.attemptId) != null
            else database.readingSetDao().attempt(source.attemptId) != null
        MistakeDetail(entry, source, dao.draft(id)?.let { EvoJson.decodeFromString(it.draftJson) },
            dao.reviews(id).map { EvoJson.decodeFromString(it.attemptJson) }, available)
    }

    override suspend fun openDraft(id: String): MistakeDetail = database.operations.write { database.withTransaction {
        val detail = detail(id)
        if (detail.draft != null) return@withTransaction detail
        val draftId = UUID.randomUUID().toString()
        val now = Instant.now().toString()
        val draft = MistakeReviewDraft(draftId, id, Draft(draftId, detail.entry.assetId, now,
            currentQuestionId = detail.entry.group(detail.source).questions.first().id, pane = "questions"))
        dao.insertDraft(ReviewDraftEntity(id, draftId, 0, now, EvoJson.encodeToString(draft)))
        detail.copy(draft = draft)
    } }

    override suspend fun saveDraft(draft: MistakeReviewDraft) { database.operations.write { database.withTransaction {
        if (dao.attempt(draft.id) != null) return@withTransaction
        val detail = detail(draft.mistakeId)
        val current = requireNotNull(dao.draft(draft.mistakeId)) { "Review draft is unavailable" }
        require(current.draftId == draft.id) { "Review draft was replaced" }
        if (current.revision > draft.practice.revision) return@withTransaction
        draft.validate(detail.entry, detail.source)
        check(dao.updateDraft(draft.mistakeId, draft.id, draft.practice.revision, Instant.now().toString(), EvoJson.encodeToString(draft)) == 1)
    } } }

    override suspend fun submit(draft: MistakeReviewDraft): MistakeReviewAttempt = database.operations.write { database.withTransaction {
        dao.attempt(draft.id)?.let { return@withTransaction EvoJson.decodeFromString(it.attemptJson) }
        val detail = detail(draft.mistakeId)
        val current = requireNotNull(dao.draft(draft.mistakeId))
        require(current.draftId == draft.id && current.revision <= draft.practice.revision) { "A newer review draft exists" }
        draft.validate(detail.entry, detail.source)
        val score = ReadingScorer.score(detail.entry.practiceAsset(detail.source), draft.practice.answers)
        val attempt = MistakeReviewAttempt(draft.id, draft.mistakeId, (detail.attempts.firstOrNull()?.sequence ?: 0) + 1,
            Instant.now().toString(), draft, score)
        dao.insertAttempt(ReviewAttemptEntity(attempt.id, attempt.mistakeId, attempt.sequence, attempt.submittedAt,
            score.correct, score.total, draft.practice.durationMs, EvoJson.encodeToString(attempt)))
        dao.removeDraft(draft.id)
        attempt
    } }

    override suspend fun delete(id: String) { database.operations.write { database.withTransaction {
        dao.deleteEntry(id); dao.clearUnusedSources()
    } } }
}

/** Invoked inside the caller's existing submission transaction; never runs on ordinary startup. */
suspend fun collectSubmittedMistakes(database: EvoDatabase, kind: String, raw: String) {
    val collected = collectMistakes(kind, raw)
    if (collected.entries.isEmpty()) return
    val dao = database.mistakeReviewDao()
    dao.insertSource(MistakeSourceEntity(collected.source.id, EvoJson.encodeToString(collected.source)))
    collected.entries.forEach { dao.insertEntry(MistakeEntity(it.id, it.sourceId, EvoJson.encodeToString(it))) }
}

object MistakeSchema {
    fun migrate(db: SupportSQLiteDatabase) {
        db.execSQL("CREATE TABLE IF NOT EXISTS `mistake_sources` (`id` TEXT NOT NULL, `snapshotJson` TEXT NOT NULL, PRIMARY KEY(`id`))")
        db.execSQL("CREATE TABLE IF NOT EXISTS `mistakes` (`id` TEXT NOT NULL, `sourceId` TEXT NOT NULL, `entryJson` TEXT NOT NULL, PRIMARY KEY(`id`), FOREIGN KEY(`sourceId`) REFERENCES `mistake_sources`(`id`) ON UPDATE NO ACTION ON DELETE RESTRICT)")
        db.execSQL("CREATE INDEX IF NOT EXISTS `index_mistakes_sourceId` ON `mistakes` (`sourceId`)")
        db.execSQL("CREATE TABLE IF NOT EXISTS `review_drafts` (`mistakeId` TEXT NOT NULL, `draftId` TEXT NOT NULL, `revision` INTEGER NOT NULL, `updatedAt` TEXT NOT NULL, `draftJson` TEXT NOT NULL, PRIMARY KEY(`mistakeId`), FOREIGN KEY(`mistakeId`) REFERENCES `mistakes`(`id`) ON UPDATE NO ACTION ON DELETE CASCADE)")
        db.execSQL("CREATE UNIQUE INDEX IF NOT EXISTS `index_review_drafts_draftId` ON `review_drafts` (`draftId`)")
        db.execSQL("CREATE TABLE IF NOT EXISTS `review_attempts` (`id` TEXT NOT NULL, `mistakeId` TEXT NOT NULL, `sequence` INTEGER NOT NULL, `submittedAt` TEXT NOT NULL, `correct` REAL NOT NULL, `total` REAL NOT NULL, `durationMs` INTEGER NOT NULL, `attemptJson` TEXT NOT NULL, PRIMARY KEY(`id`), FOREIGN KEY(`mistakeId`) REFERENCES `mistakes`(`id`) ON UPDATE NO ACTION ON DELETE CASCADE)")
        db.execSQL("CREATE UNIQUE INDEX IF NOT EXISTS `index_review_attempts_mistakeId_sequence` ON `review_attempts` (`mistakeId`, `sequence`)")
        for ((table, kind) in listOf("attempts" to "passage", "set_attempts" to "set")) {
            db.query("SELECT attemptJson FROM $table ORDER BY id").use { cursor ->
                while (cursor.moveToNext()) {
                    val collected = collectMistakes(kind, cursor.getString(0))
                    if (collected.entries.isEmpty()) continue
                    db.execSQL("INSERT INTO mistake_sources (id, snapshotJson) VALUES (?, ?)", arrayOf(collected.source.id, EvoJson.encodeToString(collected.source)))
                    collected.entries.forEach { db.execSQL("INSERT INTO mistakes (id, sourceId, entryJson) VALUES (?, ?, ?)", arrayOf(it.id, it.sourceId, EvoJson.encodeToString(it))) }
                }
            }
        }
    }
}
