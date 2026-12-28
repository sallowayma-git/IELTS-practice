package org.ielts.evo.android.data

import android.content.Context
import androidx.room.*
import java.time.Instant
import java.util.UUID
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.withContext
import kotlinx.serialization.encodeToString
import org.ielts.evo.android.domain.*

@Entity(tableName = "set_drafts", indices = [Index(value = ["draftId"], unique = true)])
data class SetDraftEntity(@PrimaryKey val setId: String, val draftId: String, val revision: Long,
    val updatedAt: String, val draftJson: String, val snapshotJson: String)

@Entity(tableName = "set_attempts", indices = [Index(value = ["setId"])])
data class SetAttemptEntity(@PrimaryKey val id: String, val setId: String, val title: String,
    val submittedAt: String, val correct: Double, val total: Double, val durationMs: Long, val attemptJson: String)

@Dao
interface ReadingSetDao {
    @Query("SELECT * FROM set_drafts ORDER BY setId") fun drafts(): Flow<List<SetDraftEntity>>
    @Query("SELECT * FROM set_drafts ORDER BY setId") suspend fun backupDrafts(): List<SetDraftEntity>
    @Query("SELECT * FROM set_attempts ORDER BY id") suspend fun backupAttempts(): List<SetAttemptEntity>
    @Query("SELECT * FROM set_drafts WHERE setId = :id") suspend fun draft(id: String): SetDraftEntity?
    @Query("SELECT * FROM set_attempts WHERE id = :id") suspend fun attempt(id: String): SetAttemptEntity?
    @Insert(onConflict = OnConflictStrategy.ABORT) suspend fun insertDraft(row: SetDraftEntity)
    @Insert(onConflict = OnConflictStrategy.ABORT) suspend fun insertAttempt(row: SetAttemptEntity)
    @Query("UPDATE set_drafts SET draftJson = :json, revision = :revision, updatedAt = :updatedAt WHERE setId = :setId AND draftId = :id AND revision <= :revision")
    suspend fun updateDraft(setId: String, id: String, revision: Long, updatedAt: String, json: String): Int
    @Query("DELETE FROM set_drafts WHERE draftId = :id") suspend fun removeDraft(id: String)
    @Query("DELETE FROM set_drafts") suspend fun clearDrafts()
    @Query("DELETE FROM set_attempts") suspend fun clearAttempts()
    @Query("DELETE FROM set_attempts WHERE id IN (:ids)") suspend fun deleteAttempts(ids: List<String>): Int
}

data class SetPracticeSession(val snapshot: ReadingSetSnapshot, val draft: SetDraft) {
    fun active() = PracticeSession(snapshot.assets.single { it.id == draft.activeAssetId }, draft.passageDraft())
}

interface ReadingSetRepository {
    val drafts: Flow<List<SetDraftEntity>>
    suspend fun sets(): List<ReadingSetSnapshot>
    suspend fun openDraft(setId: String): SetPracticeSession
    suspend fun saveDraft(draft: SetDraft)
    suspend fun submit(draft: SetDraft): SetAttempt
    suspend fun attempt(id: String): SetAttempt
}

class RoomReadingSetRepository(private val database: EvoDatabase,
    private val loadSets: suspend () -> List<ReadingSetSnapshot>) : ReadingSetRepository {
    private val dao = database.readingSetDao()
    override val drafts = dao.drafts()
    override suspend fun sets(): List<ReadingSetSnapshot> = loadSets().also { sets ->
        require(sets.map { it.definition.id }.distinct().size == sets.size)
        sets.forEach { it.validate() }
    }
    override suspend fun openDraft(setId: String): SetPracticeSession = database.operations.write { database.withTransaction {
        dao.draft(setId)?.let { return@withTransaction SetPracticeSession(EvoJson.decodeFromString(it.snapshotJson),
            EvoJson.decodeFromString<SetDraft>(it.draftJson)).also { session -> session.draft.validate(session.snapshot) } }
        val snapshot = sets().single { it.definition.id == setId }
        val now = Instant.now().toString()
        val draft = SetDraft(UUID.randomUUID().toString(), setId, now,
            snapshot.assets.associate { it.id to SetPassageState(currentQuestionId = it.questions.first().id) }, snapshot.assets.first().id)
        dao.insertDraft(SetDraftEntity(setId, draft.id, 0, now, EvoJson.encodeToString(draft), EvoJson.encodeToString(snapshot)))
        SetPracticeSession(snapshot, draft)
    } }
    override suspend fun saveDraft(draft: SetDraft) { database.operations.write { database.withTransaction {
        if (dao.attempt(draft.id) != null) return@withTransaction
        val row = requireNotNull(dao.draft(draft.setId)) { "Set draft is unavailable" }
        require(row.draftId == draft.id) { "Set draft was replaced" }
        if (row.revision > draft.revision) return@withTransaction
        draft.validate(EvoJson.decodeFromString(row.snapshotJson))
        check(dao.updateDraft(draft.setId, draft.id, draft.revision, Instant.now().toString(), EvoJson.encodeToString(draft)) == 1)
    } } }
    override suspend fun submit(draft: SetDraft): SetAttempt = database.operations.write { database.withTransaction {
        dao.attempt(draft.id)?.let { return@withTransaction EvoJson.decodeFromString(it.attemptJson) }
        val row = requireNotNull(dao.draft(draft.setId)) { "Set draft is unavailable" }
        require(row.draftId == draft.id && row.revision <= draft.revision) { "A newer set draft exists" }
        val snapshot: ReadingSetSnapshot = EvoJson.decodeFromString(row.snapshotJson)
        val attempt = ReadingSetScorer.score(snapshot, draft, Instant.now().toString())
        dao.insertAttempt(SetAttemptEntity(attempt.id, draft.setId, snapshot.definition.title, attempt.submittedAt,
            attempt.correct, attempt.total, draft.durationMs, EvoJson.encodeToString(attempt)))
        collectSubmittedMistakes(database, "set", EvoJson.encodeToString(attempt))
        dao.removeDraft(draft.id)
        attempt
    } }
    override suspend fun attempt(id: String): SetAttempt = EvoJson.decodeFromString<SetAttempt>(
        requireNotNull(dao.attempt(id)) { "Set attempt is unavailable" }.attemptJson).also { it.validate() }

    companion object {
        fun create(context: Context, database: EvoDatabase, reading: ReadingRepository) = RoomReadingSetRepository(database) {
            val catalog = withContext(Dispatchers.IO) {
                context.assets.open("reading/sets.json").bufferedReader(Charsets.UTF_8).use { EvoJson.decodeFromString<ReadingSetCatalog>(it.readText()) }
            }
            require(catalog.schemaVersion == 1)
            val assets = reading.assets().associateBy { it.id }
            catalog.sets.map { definition -> ReadingSetSnapshot(definition, definition.assetIds.map { assets.getValue(it) }) }
        }
    }
}
