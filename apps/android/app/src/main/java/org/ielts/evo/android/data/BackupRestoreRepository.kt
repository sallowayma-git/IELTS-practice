package org.ielts.evo.android.data

import androidx.room.withTransaction
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import org.ielts.evo.android.domain.*

interface BackupRestoreRepository {
    suspend fun current(): LocalRestoreState
    suspend fun replace(snapshot: BackupSnapshot, expected: String): LocalRestoreState
}

class RoomBackupRestoreRepository(private val database: EvoDatabase) : BackupRestoreRepository {
    private val backups = RoomBackupRepository(database)
    override suspend fun current() = withContext(Dispatchers.IO) { backups.capture().localState() }

    override suspend fun replace(snapshot: BackupSnapshot, expected: String): LocalRestoreState = withContext(Dispatchers.IO) {
        snapshot.validate()
        val canonical = snapshot.canonical()
        database.operations.replace { database.withTransaction {
            val before = current()
            if (before.fingerprint != expected) throw StaleRestorePreview(before)
            val reading = database.readingDao()
            val annotations = database.annotationDao()
            val sets = database.readingSetDao()
            val mistakes = database.mistakeReviewDao()
            val vocabulary = database.vocabularyDao()
            val dictation = database.dictationDao()
            val study = database.vocabularyStudyDao()
            study.clear()
            dictation.clearDrafts(); dictation.clearAttempts()
            vocabulary.clear()
            mistakes.clearAttempts(); mistakes.clearDrafts(); mistakes.clearEntries(); mistakes.clearSources()
            annotations.clearAnnotations()
            annotations.clearVersions()
            reading.clearDrafts()
            reading.clearAttempts()
            sets.clearDrafts()
            sets.clearAttempts()
            canonical.annotationVersions.forEach { annotations.insertVersion(AnnotationVersionEntity(it.id, it.assetId, it.title, it.createdAt, it.assetJson)) }
            canonical.drafts.forEach { reading.insertDraft(DraftEntity(it.assetId, it.draftId, it.revision, it.updatedAt, it.draftJson, it.assetJson)) }
            canonical.attempts.forEach { reading.insertAttempt(AttemptEntity(it.id, it.assetId, it.title, it.submittedAt, it.correct, it.total, it.durationMs, it.attemptJson)) }
            canonical.setDrafts.forEach { sets.insertDraft(SetDraftEntity(it.setId, it.draftId, it.revision, it.updatedAt, it.draftJson, it.snapshotJson)) }
            canonical.setAttempts.forEach { sets.insertAttempt(SetAttemptEntity(it.id, it.setId, it.title, it.submittedAt, it.correct, it.total, it.durationMs, it.attemptJson)) }
            canonical.annotations.forEach { annotations.insert(AnnotationEntity(it.id, it.versionId, it.blockIndex, it.start, it.end, it.quote, it.note, it.createdAt, it.updatedAt, it.revision)) }
            canonical.mistakeSources.forEach { mistakes.insertSource(MistakeSourceEntity(it.id, it.snapshotJson)) }
            canonical.mistakes.forEach { mistakes.insertEntry(MistakeEntity(it.id, it.sourceId, it.entryJson)) }
            canonical.reviewDrafts.forEach { mistakes.insertDraft(ReviewDraftEntity(it.mistakeId, it.draftId, it.revision, it.updatedAt, it.draftJson)) }
            canonical.reviewAttempts.forEach { mistakes.insertAttempt(ReviewAttemptEntity(it.id, it.mistakeId, it.sequence, it.submittedAt, it.correct, it.total, it.durationMs, it.attemptJson)) }
            canonical.vocabulary.forEach { vocabulary.insert(VocabularyEntity(it.id, it.identity, it.createdAt, it.updatedAt, it.revision, it.entryJson)) }
            canonical.dictationDrafts.forEach { dictation.insertDraft(DictationDraftEntity(it.id, it.revision, it.updatedAt, it.draftJson)) }
            canonical.dictationAttempts.forEach { dictation.insertAttempt(DictationAttemptEntity(it.id, it.submittedAt, it.correct, it.total, it.durationMs, it.attemptJson)) }
            canonical.vocabularyStudy.forEach { study.insert(VocabularyStudyEntity.from(it)) }
            val actual = backups.capture()
            check(actual == canonical) { "Restore readback did not match the validated snapshot" }
            actual.localState()
        } }
    }
}
