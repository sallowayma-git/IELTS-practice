package org.ielts.evo.android

import androidx.test.platform.app.InstrumentationRegistry
import androidx.room.withTransaction
import org.ielts.evo.android.data.*
import org.ielts.evo.android.domain.*
import kotlinx.serialization.encodeToString

internal fun backupFixture(): BackupSnapshot = InstrumentationRegistry.getInstrumentation().context.assets
    .open("backup-v1-learning-data.json").bufferedReader().use { EvoJson.decodeFromString(it.readText()) }

internal suspend fun seedBackupFixture(database: EvoDatabase, data: BackupSnapshot = backupFixture()) {
    database.withTransaction {
        data.drafts.forEach { database.readingDao().insertDraft(DraftEntity(it.assetId, it.draftId, it.revision, it.updatedAt, it.draftJson, it.assetJson)) }
        data.attempts.forEach { database.readingDao().insertAttempt(AttemptEntity(it.id, it.assetId, it.title, it.submittedAt, it.correct, it.total, it.durationMs, it.attemptJson)) }
        data.annotationVersions.forEach { database.annotationDao().insertVersion(AnnotationVersionEntity(it.id, it.assetId, it.title, it.createdAt, it.assetJson)) }
        data.annotations.forEach { database.annotationDao().insert(AnnotationEntity(it.id, it.versionId, it.blockIndex, it.start, it.end, it.quote, it.note, it.createdAt, it.updatedAt, it.revision)) }
        data.setDrafts.forEach { database.readingSetDao().insertDraft(SetDraftEntity(it.setId, it.draftId, it.revision, it.updatedAt, it.draftJson, it.snapshotJson)) }
        data.setAttempts.forEach { database.readingSetDao().insertAttempt(SetAttemptEntity(it.id, it.setId, it.title, it.submittedAt, it.correct, it.total, it.durationMs, it.attemptJson)) }
    }
}

internal fun sixTableFixture(): BackupSnapshot {
    val context = InstrumentationRegistry.getInstrumentation().targetContext
    val pack = context.assets.open("reading/pack.json").bufferedReader().use { EvoJson.decodeFromString<ReadingPack>(it.readText()) }
    val catalog = context.assets.open("reading/sets.json").bufferedReader().use { EvoJson.decodeFromString<ReadingSetCatalog>(it.readText()) }
    fun snapshot(i: Int) = catalog.sets[i].let { d -> ReadingSetSnapshot(d, d.assetIds.map { id -> pack.assets.single { it.id == id } }) }
    fun draft(s: ReadingSetSnapshot) = SetDraft("fixture-${s.definition.id}", s.definition.id, "2026-12-27T00:00:00Z",
        s.assets.associate { it.id to SetPassageState(answers = mapOf("q1" to listOf("fixture 😀")), marked = setOf("q1"),
            currentQuestionId = "q1", pane = "questions", passageOffset = 24, questionOffset = 17) }, s.assets[1].id,
        durationMs = 12345, manuallyPaused = true, revision = 8)
    val content = snapshot(0)
    val draft = draft(content)
    val attemptContent = snapshot(1)
    val attempt = ReadingSetScorer.score(attemptContent, draft(attemptContent), "2026-12-27T01:00:00Z")
    return backupFixture().copy(
        setDrafts = listOf(BackupSetDraft(draft.setId, draft.id, draft.revision, draft.startedAt,
            "\n " + EvoJson.encodeToString(draft) + "\n", " " + EvoJson.encodeToString(content) + "\n")),
        setAttempts = listOf(BackupSetAttempt(attempt.id, attempt.draft.setId, attemptContent.definition.title, attempt.submittedAt,
            attempt.correct, attempt.total, attempt.draft.durationMs, "\n" + EvoJson.encodeToString(attempt) + " ")),
    )
}
