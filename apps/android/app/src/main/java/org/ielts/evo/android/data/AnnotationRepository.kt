package org.ielts.evo.android.data

import androidx.room.*
import java.time.Instant
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.map
import kotlinx.serialization.encodeToString
import org.ielts.evo.android.domain.*

@Entity(tableName = "annotation_versions", indices = [Index("assetId")])
data class AnnotationVersionEntity(
    @PrimaryKey val id: String,
    val assetId: String,
    val title: String,
    val createdAt: String,
    val assetJson: String,
)

@Entity(tableName = "annotations", foreignKeys = [ForeignKey(
    entity = AnnotationVersionEntity::class, parentColumns = ["id"], childColumns = ["versionId"], onDelete = ForeignKey.RESTRICT,
)], indices = [Index(value = ["versionId", "blockIndex", "start", "end"], unique = true)])
data class AnnotationEntity(
    @PrimaryKey val id: String,
    val versionId: String,
    val blockIndex: Int,
    val start: Int,
    val end: Int,
    val quote: String,
    val note: String,
    val createdAt: String,
    val updatedAt: String,
    val revision: Long,
) {
    fun model() = PassageAnnotation(id, versionId, AnnotationAnchor(blockIndex, start, end, quote), note, createdAt, updatedAt, revision)
}

@Dao
interface AnnotationDao {
    @Query("DELETE FROM annotations")
    suspend fun clearAnnotations()

    @Query("DELETE FROM annotation_versions")
    suspend fun clearVersions()

    @Query("SELECT * FROM annotation_versions ORDER BY id")
    suspend fun backupVersions(): List<AnnotationVersionEntity>

    @Query("SELECT * FROM annotations ORDER BY id")
    suspend fun backupAnnotations(): List<AnnotationEntity>

    @Query("SELECT * FROM annotations WHERE versionId = :versionId ORDER BY blockIndex, start, end, id")
    fun annotations(versionId: String): Flow<List<AnnotationEntity>>

    @Query("SELECT v.id, v.assetId, v.title, v.createdAt, COUNT(a.id) AS count FROM annotation_versions v LEFT JOIN annotations a ON a.versionId = v.id WHERE v.assetId = :assetId GROUP BY v.id ORDER BY v.createdAt DESC, v.id")
    fun versions(assetId: String): Flow<List<AnnotationVersion>>

    @Query("SELECT * FROM annotation_versions WHERE id = :id")
    suspend fun version(id: String): AnnotationVersionEntity?

    @Query("SELECT * FROM annotations WHERE versionId = :versionId AND blockIndex = :blockIndex AND start = :start AND end = :end")
    suspend fun atRange(versionId: String, blockIndex: Int, start: Int, end: Int): AnnotationEntity?

    @Query("SELECT * FROM annotations WHERE id = :id")
    suspend fun annotation(id: String): AnnotationEntity?

    @Insert(onConflict = OnConflictStrategy.ABORT)
    suspend fun insertVersion(version: AnnotationVersionEntity)

    @Insert(onConflict = OnConflictStrategy.ABORT)
    suspend fun insert(annotation: AnnotationEntity)

    @Query("UPDATE annotations SET note = :note, updatedAt = :time, revision = revision + 1 WHERE id = :id AND versionId = :versionId AND revision = :revision")
    suspend fun update(id: String, versionId: String, revision: Long, note: String, time: String): Int

    @Query("DELETE FROM annotations WHERE id = :id AND versionId = :versionId AND revision = :revision")
    suspend fun delete(id: String, versionId: String, revision: Long): Int
}

interface AnnotationRepository {
    fun annotations(versionId: String): Flow<List<PassageAnnotation>>
    fun versions(assetId: String): Flow<List<AnnotationVersion>>
    suspend fun versionAsset(versionId: String): ReadingAsset
    suspend fun create(asset: ReadingAsset, anchor: AnnotationAnchor, note: String, id: String): PassageAnnotation
    suspend fun update(annotation: PassageAnnotation, note: String): PassageAnnotation
    suspend fun delete(annotation: PassageAnnotation)
}

class RoomAnnotationRepository(private val database: EvoDatabase) : AnnotationRepository {
    private val dao = database.annotationDao()
    override fun annotations(versionId: String) = dao.annotations(versionId).map { rows -> rows.map { it.model() } }
    override fun versions(assetId: String) = dao.versions(assetId)
    override suspend fun versionAsset(versionId: String): ReadingAsset {
        val asset = EvoJson.decodeFromString<ReadingAsset>(requireNotNull(dao.version(versionId)).assetJson)
        check(AnnotationContent.versionId(asset) == versionId) { "Invalid content snapshot" }
        return asset
    }

    override suspend fun create(asset: ReadingAsset, anchor: AnnotationAnchor, note: String, id: String): PassageAnnotation = database.operations.write { database.withTransaction {
        AnnotationContent.validate(asset, anchor)
        require(id.isNotBlank())
        val versionId = AnnotationContent.versionId(asset)
        dao.atRange(versionId, anchor.blockIndex, anchor.start, anchor.end)?.let { return@withTransaction it.model() }
        val time = Instant.now().toString()
        if (dao.version(versionId) == null) {
            dao.insertVersion(AnnotationVersionEntity(versionId, asset.id, asset.title, time, EvoJson.encodeToString(asset)))
        }
        val row = AnnotationEntity(id, versionId, anchor.blockIndex, anchor.start, anchor.end, anchor.quote, note, time, time, 0)
        dao.insert(row)
        row.model()
    } }

    override suspend fun update(annotation: PassageAnnotation, note: String): PassageAnnotation = database.operations.write { database.withTransaction {
        val current = requireNotNull(dao.annotation(annotation.id)) { "Annotation was removed" }
        require(current.model() == annotation) { "Annotation has changed; reopen it before editing" }
        AnnotationContent.validate(versionAsset(annotation.versionId), annotation.anchor)
        check(dao.update(annotation.id, annotation.versionId, annotation.revision, note, Instant.now().toString()) == 1)
        requireNotNull(dao.annotation(annotation.id)).model()
    } }

    override suspend fun delete(annotation: PassageAnnotation) = database.operations.write { database.withTransaction {
        val current = dao.annotation(annotation.id) ?: return@withTransaction
        require(current.model() == annotation) { "Annotation has changed; reopen it before deleting" }
        check(dao.delete(annotation.id, annotation.versionId, annotation.revision) == 1)
    } }
}
