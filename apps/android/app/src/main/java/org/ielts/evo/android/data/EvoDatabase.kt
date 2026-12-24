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
import androidx.room.migration.Migration
import androidx.sqlite.db.SupportSQLiteDatabase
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
    @Query("DELETE FROM drafts")
    suspend fun clearDrafts()

    @Query("DELETE FROM attempts")
    suspend fun clearAttempts()

    @Query("SELECT * FROM drafts ORDER BY assetId")
    suspend fun backupDrafts(): List<DraftEntity>

    @Query("SELECT * FROM attempts ORDER BY id")
    suspend fun backupAttempts(): List<AttemptEntity>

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

    @Query("DELETE FROM attempts WHERE id IN (:ids)")
    suspend fun deleteAttempts(ids: List<String>): Int

    @Query("SELECT id, assetId, title, submittedAt, correct, total, durationMs FROM attempts ORDER BY submittedAt DESC")
    fun history(): Flow<List<AttemptSummary>>
}

@Database(entities = [DraftEntity::class, AttemptEntity::class, AnnotationVersionEntity::class, AnnotationEntity::class], version = 2, exportSchema = true)
abstract class EvoDatabase : RoomDatabase() {
    val operations = LearningDataCoordinator()
    abstract fun readingDao(): ReadingDao
    abstract fun annotationDao(): AnnotationDao

    companion object {
        val MIGRATION_1_2 = object : Migration(1, 2) {
            override fun migrate(db: SupportSQLiteDatabase) {
                db.execSQL("CREATE TABLE IF NOT EXISTS `annotation_versions` (`id` TEXT NOT NULL, `assetId` TEXT NOT NULL, `title` TEXT NOT NULL, `createdAt` TEXT NOT NULL, `assetJson` TEXT NOT NULL, PRIMARY KEY(`id`))")
                db.execSQL("CREATE INDEX IF NOT EXISTS `index_annotation_versions_assetId` ON `annotation_versions` (`assetId`)")
                db.execSQL("CREATE TABLE IF NOT EXISTS `annotations` (`id` TEXT NOT NULL, `versionId` TEXT NOT NULL, `blockIndex` INTEGER NOT NULL, `start` INTEGER NOT NULL, `end` INTEGER NOT NULL, `quote` TEXT NOT NULL, `note` TEXT NOT NULL, `createdAt` TEXT NOT NULL, `updatedAt` TEXT NOT NULL, `revision` INTEGER NOT NULL, PRIMARY KEY(`id`), FOREIGN KEY(`versionId`) REFERENCES `annotation_versions`(`id`) ON UPDATE NO ACTION ON DELETE RESTRICT)")
                db.execSQL("CREATE UNIQUE INDEX IF NOT EXISTS `index_annotations_versionId_blockIndex_start_end` ON `annotations` (`versionId`, `blockIndex`, `start`, `end`)")
            }
        }

        fun open(context: Context): EvoDatabase = Room.databaseBuilder(context, EvoDatabase::class.java, "evo-reading.db")
            .addMigrations(MIGRATION_1_2)
            .build()
    }
}
