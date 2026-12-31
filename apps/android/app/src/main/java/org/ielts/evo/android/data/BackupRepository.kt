package org.ielts.evo.android.data

import androidx.room.withTransaction
import org.ielts.evo.android.domain.*

fun interface BackupRepository {
    suspend fun capture(): BackupSnapshot
}

class RoomBackupRepository(private val database: EvoDatabase) : BackupRepository {
    override suspend fun capture(): BackupSnapshot = database.withTransaction {
        check(database.openHelper.readableDatabase.version == 7)
        BackupSnapshot(
            database.readingDao().backupDrafts().map { BackupDraft(it.assetId, it.draftId, it.revision, it.updatedAt, it.draftJson, it.assetJson) },
            database.readingDao().backupAttempts().map { BackupAttempt(it.id, it.assetId, it.title, it.submittedAt, it.correct, it.total, it.durationMs, it.attemptJson) },
            database.annotationDao().backupVersions().map { BackupAnnotationVersion(it.id, it.assetId, it.title, it.createdAt, it.assetJson) },
            database.annotationDao().backupAnnotations().map { BackupAnnotation(it.id, it.versionId, it.blockIndex, it.start, it.end, it.quote, it.note, it.createdAt, it.updatedAt, it.revision) },
            database.readingSetDao().backupDrafts().map { BackupSetDraft(it.setId, it.draftId, it.revision, it.updatedAt, it.draftJson, it.snapshotJson) },
            database.readingSetDao().backupAttempts().map { BackupSetAttempt(it.id, it.setId, it.title, it.submittedAt, it.correct, it.total, it.durationMs, it.attemptJson) },
            database.mistakeReviewDao().sources().map { BackupMistakeSource(it.id, it.snapshotJson) },
            database.mistakeReviewDao().entries().map { BackupMistake(it.id, it.sourceId, it.entryJson) },
            database.mistakeReviewDao().drafts().map { BackupReviewDraft(it.mistakeId, it.draftId, it.revision, it.updatedAt, it.draftJson) },
            database.mistakeReviewDao().attempts().map { BackupReviewAttempt(it.id, it.mistakeId, it.sequence, it.submittedAt, it.correct, it.total, it.durationMs, it.attemptJson) },
            database.vocabularyDao().backup().map { BackupVocabulary(it.id, it.identity, it.createdAt, it.updatedAt, it.revision, it.entryJson) },
            database.dictationDao().drafts().map { BackupDictationDraft(it.id, it.revision, it.updatedAt, it.draftJson) },
            database.dictationDao().attempts().map { BackupDictationAttempt(it.id, it.submittedAt, it.correct, it.total, it.durationMs, it.attemptJson) },
            database.vocabularyStudyDao().records().map { it.model() },
        )
    }
}
