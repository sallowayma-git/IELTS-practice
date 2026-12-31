package org.ielts.evo.android.data

import androidx.room.*
import androidx.room.withTransaction
import java.time.Instant
import org.ielts.evo.android.domain.VocabularyStudyRecord

@Entity(tableName = "vocabulary_study", foreignKeys = [ForeignKey(entity = VocabularyEntity::class,
    parentColumns = ["id"], childColumns = ["entryId"], onDelete = ForeignKey.CASCADE)], indices = [Index("entryId")])
data class VocabularyStudyEntity(@PrimaryKey val id: String, val kind: String, val entryId: String?,
    val lookupKey: String?, val startedAt: String, val updatedAt: String, val durationMs: Long, val revision: Long) {
    fun model() = VocabularyStudyRecord(id, kind, entryId, lookupKey, startedAt, updatedAt, durationMs, revision).also { it.validate() }
    companion object {
        fun from(record: VocabularyStudyRecord) = record.also { it.validate() }.let {
            VocabularyStudyEntity(it.id, it.kind, it.entryId, it.lookupKey, it.startedAt, it.updatedAt, it.durationMs, it.revision)
        }
    }
}

@Dao
interface VocabularyStudyDao {
    @Query("SELECT * FROM vocabulary_study ORDER BY id") suspend fun records(): List<VocabularyStudyEntity>
    @Query("SELECT * FROM vocabulary_study WHERE id=:id") suspend fun get(id: String): VocabularyStudyEntity?
    @Insert(onConflict = OnConflictStrategy.ABORT) suspend fun insert(record: VocabularyStudyEntity)
    @Query("UPDATE vocabulary_study SET updatedAt=:at, durationMs=:duration, revision=:revision WHERE id=:id AND revision=:previous")
    suspend fun update(id: String, previous: Long, revision: Long, at: String, duration: Long): Int
    @Query("DELETE FROM vocabulary_study WHERE kind='lookup'") suspend fun clearLookup()
    @Query("DELETE FROM vocabulary_study") suspend fun clear()
}

interface VocabularyStudyRepository {
    suspend fun begin(record: VocabularyStudyRecord, generation: Long)
    suspend fun save(record: VocabularyStudyRecord, generation: Long)
    suspend fun clearLookup(generation: Long)
}

class RoomVocabularyStudyRepository(private val database: EvoDatabase) : VocabularyStudyRepository {
    private val dao = database.vocabularyStudyDao()
    override suspend fun begin(record: VocabularyStudyRecord, generation: Long) = database.operations.write(generation) { database.withTransaction {
        record.validate(); require(record.revision == 0L && record.durationMs == 0L)
        val previous = dao.get(record.id)?.model()
        if (previous == null) dao.insert(VocabularyStudyEntity.from(record))
        else require(previous.copy(updatedAt = record.updatedAt, durationMs = 0, revision = 0) == record) { "Viewing identity changed" }
    } }
    override suspend fun save(record: VocabularyStudyRecord, generation: Long) = database.operations.write(generation) { database.withTransaction {
        record.validate()
        val previous = requireNotNull(dao.get(record.id)) { "Viewing was removed" }.model()
        require(previous.copy(updatedAt = record.updatedAt, durationMs = record.durationMs, revision = record.revision) == record) { "Viewing source changed" }
        if (previous.revision > record.revision) return@withTransaction
        if (previous.revision == record.revision) { require(previous == record); return@withTransaction }
        require(record.durationMs >= previous.durationMs && Instant.parse(record.updatedAt) >= Instant.parse(previous.updatedAt))
        check(dao.update(record.id, previous.revision, record.revision, record.updatedAt, record.durationMs) == 1)
    } }
    override suspend fun clearLookup(generation: Long) = database.operations.write(generation) { dao.clearLookup() }
}
