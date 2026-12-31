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
        data.mistakeSources.forEach { database.mistakeReviewDao().insertSource(MistakeSourceEntity(it.id, it.snapshotJson)) }
        data.mistakes.forEach { database.mistakeReviewDao().insertEntry(MistakeEntity(it.id, it.sourceId, it.entryJson)) }
        data.reviewDrafts.forEach { database.mistakeReviewDao().insertDraft(ReviewDraftEntity(it.mistakeId, it.draftId, it.revision, it.updatedAt, it.draftJson)) }
        data.reviewAttempts.forEach { database.mistakeReviewDao().insertAttempt(ReviewAttemptEntity(it.id, it.mistakeId, it.sequence, it.submittedAt, it.correct, it.total, it.durationMs, it.attemptJson)) }
        data.vocabulary.forEach { database.vocabularyDao().insert(VocabularyEntity(it.id, it.identity, it.createdAt, it.updatedAt, it.revision, it.entryJson)) }
        data.dictationDrafts.forEach { database.dictationDao().insertDraft(DictationDraftEntity(it.id, it.revision, it.updatedAt, it.draftJson)) }
        data.dictationAttempts.forEach { database.dictationDao().insertAttempt(DictationAttemptEntity(it.id, it.submittedAt, it.correct, it.total, it.durationMs, it.attemptJson)) }
        data.vocabularyStudy.forEach { database.vocabularyStudyDao().insert(VocabularyStudyEntity.from(it)) }
    }
}

/** Independent paragraph snapshots and verbatim JSON in the eleventh category. */
internal fun elevenTableFixture(): BackupSnapshot {
    val base = tenTableFixture()
    val source = EvoJson.decodeFromString<ReadingAsset>(base.annotationVersions.first().assetJson)
    val asset = source.copy(source = source.source.copy(sha256 = "a".repeat(64)))
    val entry = VocabularyEntry("86cf6680-b282-493f-9b8b-65255aecf35e", "fixture", "收藏释义 😀", "保留笔记",
        contexts = listOf(VocabularyContextSnapshot.capture(asset, 0, 0, 4)),
        createdAt = "2026-12-29T00:00:00Z", updatedAt = "2026-12-29T00:01:00Z", revision = 7)
    return base.copy(vocabulary = listOf(BackupVocabulary(entry.id, entry.identity, entry.createdAt,
        entry.updatedAt, entry.revision, "\n " + EvoJson.encodeToString(entry) + " \n"))).canonical().also { it.validate() }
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

/** All ten categories, including an independent source whose original history was removed. */
internal fun tenTableFixture(): BackupSnapshot {
    val base = sixTableFixture().backfillMistakes()
    val entry = EvoJson.decodeFromString<MistakeEntry>(base.mistakes.first().entryJson)
    val source = EvoJson.decodeFromString<MistakeSourceSnapshot>(base.mistakeSources.single { it.id == entry.sourceId }.snapshotJson)
    val group = entry.group(source)
    fun draft(id: String) = MistakeReviewDraft(id, entry.id, Draft(id, entry.assetId, "2026-12-28T00:00:00Z",
        answers = group.questions.associate { it.id to it.correctAnswers.take(1) }, currentQuestionId = group.questions.first().id,
        pane = "questions", passageOffset = 23, questionOffset = 19, manuallyPaused = true, durationMs = 54321, revision = 7))
    val completed = draft("fixture-review-completed")
    val attempt = MistakeReviewAttempt(completed.id, entry.id, 1, "2026-12-28T00:01:00Z", completed,
        ReadingScorer.score(entry.practiceAsset(source), completed.practice.answers))
    val pending = draft("fixture-review-pending")
    // Keep the other history category populated and retain this source independently.
    val value = base.copy(
        attempts = base.attempts.filterNot { source.kind == "passage" && it.id == source.attemptId },
        setAttempts = base.setAttempts.filterNot { source.kind == "set" && it.id == source.attemptId },
        reviewDrafts = listOf(BackupReviewDraft(entry.id, pending.id, pending.practice.revision, pending.practice.startedAt, "\n" + EvoJson.encodeToString(pending))),
        reviewAttempts = listOf(BackupReviewAttempt(attempt.id, entry.id, 1, attempt.submittedAt, attempt.score.correct, attempt.score.total,
            attempt.draft.practice.durationMs, " " + EvoJson.encodeToString(attempt))),
    )
    // An unrelated original history keeps all ten categories nonempty without collecting another source.
    val withPassage = if (value.attempts.isEmpty()) value.copy(attempts = base.attempts.map { row ->
        val old = EvoJson.decodeFromString<Attempt>(row.attemptJson)
        val changed = old.copy(id = "fixture-unrelated-history", draft = old.draft.copy(id = "fixture-unrelated-history"))
        row.copy(id = changed.id, attemptJson = EvoJson.encodeToString(changed))
    }) else value
    return (if (withPassage.setAttempts.isEmpty()) withPassage.copy(setAttempts = base.setAttempts.map { row ->
        val old = EvoJson.decodeFromString<SetAttempt>(row.attemptJson)
        val changed = old.copy(id = "fixture-unrelated-set-history", draft = old.draft.copy(id = "fixture-unrelated-set-history"))
        row.copy(id = changed.id, attemptJson = EvoJson.encodeToString(changed))
    }) else withPassage).canonical().also { it.validate() }
}
