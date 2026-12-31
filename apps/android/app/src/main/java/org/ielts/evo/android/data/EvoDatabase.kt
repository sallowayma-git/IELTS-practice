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
    val correct: Double, val total: Double, val durationMs: Long, val kind: String = "passage") {
    val key: String get() = "$kind:$id"
}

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

    @Query("SELECT id, assetId, title, submittedAt, correct, total, durationMs, 'passage' AS kind FROM attempts UNION ALL SELECT id, setId AS assetId, title, submittedAt, correct, total, durationMs, 'set' AS kind FROM set_attempts ORDER BY submittedAt DESC, kind, id DESC")
    fun history(): Flow<List<AttemptSummary>>
}

@Database(entities = [DraftEntity::class, AttemptEntity::class, AnnotationVersionEntity::class, AnnotationEntity::class,
    SetDraftEntity::class, SetAttemptEntity::class, MistakeSourceEntity::class, MistakeEntity::class,
    ReviewDraftEntity::class, ReviewAttemptEntity::class, VocabularyEntity::class,
    DictationDraftEntity::class, DictationAttemptEntity::class, VocabularyStudyEntity::class], version = 7, exportSchema = true)
abstract class EvoDatabase : RoomDatabase() {
    val operations = LearningDataCoordinator()
    abstract fun readingDao(): ReadingDao
    abstract fun annotationDao(): AnnotationDao
    abstract fun readingSetDao(): ReadingSetDao
    abstract fun mistakeReviewDao(): MistakeReviewDao
    abstract fun vocabularyDao(): VocabularyDao
    abstract fun dictationDao(): DictationDao
    abstract fun vocabularyStudyDao(): VocabularyStudyDao
    abstract fun learningStatisticsDao(): LearningStatisticsDao

    companion object {
        val MIGRATION_1_2 = object : Migration(1, 2) {
            override fun migrate(db: SupportSQLiteDatabase) {
                db.execSQL("CREATE TABLE IF NOT EXISTS `annotation_versions` (`id` TEXT NOT NULL, `assetId` TEXT NOT NULL, `title` TEXT NOT NULL, `createdAt` TEXT NOT NULL, `assetJson` TEXT NOT NULL, PRIMARY KEY(`id`))")
                db.execSQL("CREATE INDEX IF NOT EXISTS `index_annotation_versions_assetId` ON `annotation_versions` (`assetId`)")
                db.execSQL("CREATE TABLE IF NOT EXISTS `annotations` (`id` TEXT NOT NULL, `versionId` TEXT NOT NULL, `blockIndex` INTEGER NOT NULL, `start` INTEGER NOT NULL, `end` INTEGER NOT NULL, `quote` TEXT NOT NULL, `note` TEXT NOT NULL, `createdAt` TEXT NOT NULL, `updatedAt` TEXT NOT NULL, `revision` INTEGER NOT NULL, PRIMARY KEY(`id`), FOREIGN KEY(`versionId`) REFERENCES `annotation_versions`(`id`) ON UPDATE NO ACTION ON DELETE RESTRICT)")
                db.execSQL("CREATE UNIQUE INDEX IF NOT EXISTS `index_annotations_versionId_blockIndex_start_end` ON `annotations` (`versionId`, `blockIndex`, `start`, `end`)")
            }
        }

        val MIGRATION_2_3 = object : Migration(2, 3) {
            override fun migrate(db: SupportSQLiteDatabase) {
                db.execSQL("CREATE TABLE IF NOT EXISTS `set_drafts` (`setId` TEXT NOT NULL, `draftId` TEXT NOT NULL, `revision` INTEGER NOT NULL, `updatedAt` TEXT NOT NULL, `draftJson` TEXT NOT NULL, `snapshotJson` TEXT NOT NULL, PRIMARY KEY(`setId`))")
                db.execSQL("CREATE UNIQUE INDEX IF NOT EXISTS `index_set_drafts_draftId` ON `set_drafts` (`draftId`)")
                db.execSQL("CREATE TABLE IF NOT EXISTS `set_attempts` (`id` TEXT NOT NULL, `setId` TEXT NOT NULL, `title` TEXT NOT NULL, `submittedAt` TEXT NOT NULL, `correct` REAL NOT NULL, `total` REAL NOT NULL, `durationMs` INTEGER NOT NULL, `attemptJson` TEXT NOT NULL, PRIMARY KEY(`id`))")
                db.execSQL("CREATE INDEX IF NOT EXISTS `index_set_attempts_setId` ON `set_attempts` (`setId`)")
            }
        }

        val MIGRATION_3_4 = object : Migration(3, 4) {
            override fun migrate(db: SupportSQLiteDatabase) = MistakeSchema.migrate(db)
        }

        val MIGRATION_4_5 = object : Migration(4, 5) {
            override fun migrate(db: SupportSQLiteDatabase) {
                db.execSQL("CREATE TABLE IF NOT EXISTS `vocabulary_entries` (`id` TEXT NOT NULL, `identity` TEXT NOT NULL, `createdAt` TEXT NOT NULL, `updatedAt` TEXT NOT NULL, `revision` INTEGER NOT NULL, `entryJson` TEXT NOT NULL, PRIMARY KEY(`id`))")
                db.execSQL("CREATE UNIQUE INDEX IF NOT EXISTS `index_vocabulary_entries_identity` ON `vocabulary_entries` (`identity`)")
            }
        }

        val MIGRATION_5_6 = object : Migration(5, 6) {
            override fun migrate(db: SupportSQLiteDatabase) {
                db.execSQL("CREATE TABLE IF NOT EXISTS `dictation_drafts` (`id` TEXT NOT NULL, `revision` INTEGER NOT NULL, `updatedAt` TEXT NOT NULL, `draftJson` TEXT NOT NULL, PRIMARY KEY(`id`))")
                db.execSQL("CREATE TABLE IF NOT EXISTS `dictation_attempts` (`id` TEXT NOT NULL, `submittedAt` TEXT NOT NULL, `correct` INTEGER NOT NULL, `total` INTEGER NOT NULL, `durationMs` INTEGER NOT NULL, `attemptJson` TEXT NOT NULL, PRIMARY KEY(`id`))")
            }
        }

        val MIGRATION_6_7 = object : Migration(6, 7) {
            override fun migrate(db: SupportSQLiteDatabase) {
                db.execSQL("CREATE TABLE IF NOT EXISTS `vocabulary_study` (`id` TEXT NOT NULL, `kind` TEXT NOT NULL, `entryId` TEXT, `lookupKey` TEXT, `startedAt` TEXT NOT NULL, `updatedAt` TEXT NOT NULL, `durationMs` INTEGER NOT NULL, `revision` INTEGER NOT NULL, PRIMARY KEY(`id`), FOREIGN KEY(`entryId`) REFERENCES `vocabulary_entries`(`id`) ON UPDATE NO ACTION ON DELETE CASCADE)")
                db.execSQL("CREATE INDEX IF NOT EXISTS `index_vocabulary_study_entryId` ON `vocabulary_study` (`entryId`)")
            }
        }

        fun open(context: Context): EvoDatabase = Room.databaseBuilder(context, EvoDatabase::class.java, "evo-reading.db")
            .addMigrations(MIGRATION_1_2, MIGRATION_2_3, MIGRATION_3_4, MIGRATION_4_5, MIGRATION_5_6, MIGRATION_6_7)
            .build()
    }
}
