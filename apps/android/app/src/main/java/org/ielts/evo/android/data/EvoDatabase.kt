package org.ielts.evo.android.data

import android.content.Context
import androidx.room.Dao
import androidx.room.Database
import androidx.room.Entity
import androidx.room.Index
import androidx.room.Insert
import androidx.room.OnConflictStrategy
import androidx.room.PrimaryKey
import androidx.room.Query
import androidx.room.Room
import androidx.room.RoomDatabase
import kotlinx.coroutines.flow.Flow

@Entity(tableName = "drafts", indices = [Index(value = ["draftId"], unique = true)])
data class DraftEntity(
    @PrimaryKey val assetId: String,
    val draftId: String,
    val revision: Long,
    val updatedAt: String,
    val draftJson: String,
    val assetJson: String,
)

@Entity(tableName = "attempts", indices = [Index(value = ["assetId"])])
data class AttemptEntity(
    @PrimaryKey val id: String,
    val assetId: String,
    val title: String,
    val submittedAt: String,
    val correct: Double,
    val total: Double,
    val durationMs: Long,
    val attemptJson: String,
)

data class DraftSummary(val assetId: String, val draftId: String, val updatedAt: String)
data class AttemptSummary(val id: String, val assetId: String, val title: String, val submittedAt: String,
    val correct: Double, val total: Double, val durationMs: Long)

@Dao
interface ReadingDao {
    @Query("SELECT * FROM drafts WHERE assetId = :assetId")
    suspend fun draft(assetId: String): DraftEntity?

    @Insert(onConflict = OnConflictStrategy.ABORT)
    suspend fun insertDraft(draft: DraftEntity)

    @Query("UPDATE drafts SET draftJson = :json, revision = :revision, updatedAt = :updatedAt WHERE assetId = :assetId AND draftId = :id AND revision <= :revision")
    suspend fun updateDraft(assetId: String, id: String, json: String, revision: Long, updatedAt: String): Int

    @Query("DELETE FROM drafts WHERE draftId = :id")
    suspend fun removeDraft(id: String)

    @Query("SELECT assetId, draftId, updatedAt FROM drafts")
    fun drafts(): Flow<List<DraftSummary>>

    @Insert(onConflict = OnConflictStrategy.ABORT)
    suspend fun insertAttempt(attempt: AttemptEntity)

    @Query("SELECT * FROM attempts WHERE id = :id")
    suspend fun attempt(id: String): AttemptEntity?

    @Query("SELECT id, assetId, title, submittedAt, correct, total, durationMs FROM attempts ORDER BY submittedAt DESC")
    fun history(): Flow<List<AttemptSummary>>
}

@Database(entities = [DraftEntity::class, AttemptEntity::class], version = 1, exportSchema = true)
abstract class EvoDatabase : RoomDatabase() {
    abstract fun readingDao(): ReadingDao

    companion object {
        fun open(context: Context): EvoDatabase = Room.databaseBuilder(context, EvoDatabase::class.java, "evo-reading.db")
            // Add explicit migrations when schema 2 is introduced. Never reset user data.
            .build()
    }
}
