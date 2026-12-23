package org.ielts.evo.android

import androidx.test.platform.app.InstrumentationRegistry
import androidx.room.withTransaction
import org.ielts.evo.android.data.*
import org.ielts.evo.android.domain.*

internal fun backupFixture(): BackupSnapshotV1 = InstrumentationRegistry.getInstrumentation().context.assets
    .open("backup-v1-learning-data.json").bufferedReader().use { EvoJson.decodeFromString(it.readText()) }

internal suspend fun seedBackupFixture(database: EvoDatabase, data: BackupSnapshotV1 = backupFixture()) {
    database.withTransaction {
        data.drafts.forEach { database.readingDao().insertDraft(DraftEntity(it.assetId, it.draftId, it.revision, it.updatedAt, it.draftJson, it.assetJson)) }
        data.attempts.forEach { database.readingDao().insertAttempt(AttemptEntity(it.id, it.assetId, it.title, it.submittedAt, it.correct, it.total, it.durationMs, it.attemptJson)) }
        data.annotationVersions.forEach { database.annotationDao().insertVersion(AnnotationVersionEntity(it.id, it.assetId, it.title, it.createdAt, it.assetJson)) }
        data.annotations.forEach { database.annotationDao().insert(AnnotationEntity(it.id, it.versionId, it.blockIndex, it.start, it.end, it.quote, it.note, it.createdAt, it.updatedAt, it.revision)) }
    }
}
