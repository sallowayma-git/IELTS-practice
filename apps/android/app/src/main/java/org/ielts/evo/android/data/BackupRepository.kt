package org.ielts.evo.android.data

import androidx.room.withTransaction
import org.ielts.evo.android.domain.*

fun interface BackupRepository {
    suspend fun capture(): BackupSnapshotV1
}

class RoomBackupRepository(private val database: EvoDatabase) : BackupRepository {
    override suspend fun capture(): BackupSnapshotV1 = database.withTransaction {
        check(database.openHelper.readableDatabase.version == 2)
        BackupSnapshotV1(
            database.readingDao().backupDrafts().map { BackupDraft(it.assetId, it.draftId, it.revision, it.updatedAt, it.draftJson, it.assetJson) },
            database.readingDao().backupAttempts().map { BackupAttempt(it.id, it.assetId, it.title, it.submittedAt, it.correct, it.total, it.durationMs, it.attemptJson) },
            database.annotationDao().backupVersions().map { BackupAnnotationVersion(it.id, it.assetId, it.title, it.createdAt, it.assetJson) },
            database.annotationDao().backupAnnotations().map { BackupAnnotation(it.id, it.versionId, it.blockIndex, it.start, it.end, it.quote, it.note, it.createdAt, it.updatedAt, it.revision) },
        )
    }
}
