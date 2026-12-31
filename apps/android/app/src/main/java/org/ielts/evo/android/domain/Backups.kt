package org.ielts.evo.android.domain

import java.io.File
import java.security.MessageDigest
import java.time.Instant
import java.util.zip.ZipEntry
import java.util.zip.ZipFile
import java.util.zip.ZipOutputStream
import kotlinx.serialization.Serializable
import kotlinx.serialization.encodeToString

@Serializable
data class BackupDraft(val assetId: String, val draftId: String, val revision: Long,
    val updatedAt: String, val draftJson: String, val assetJson: String)

@Serializable
data class BackupAttempt(val id: String, val assetId: String, val title: String,
    val submittedAt: String, val correct: Double, val total: Double, val durationMs: Long,
    val attemptJson: String)

@Serializable
data class BackupAnnotationVersion(val id: String, val assetId: String, val title: String,
    val createdAt: String, val assetJson: String)

@Serializable
data class BackupAnnotation(val id: String, val versionId: String, val blockIndex: Int,
    val start: Int, val end: Int, val quote: String, val note: String,
    val createdAt: String, val updatedAt: String, val revision: Long)

@Serializable
data class BackupCounts(val drafts: Int, val attempts: Int, val annotationVersions: Int, val annotations: Int,
    val setDrafts: Int = 0, val setAttempts: Int = 0, val mistakeSources: Int = 0, val mistakes: Int = 0,
    val reviewDrafts: Int = 0, val reviewAttempts: Int = 0, val vocabulary: Int = 0,
    val dictationDrafts: Int = 0, val dictationAttempts: Int = 0, val vocabularyStudy: Int = 0)

@Serializable
data class BackupDictationDraft(val id: String, val revision: Long, val updatedAt: String, val draftJson: String)
@Serializable
data class BackupDictationAttempt(val id: String, val submittedAt: String, val correct: Int,
    val total: Int, val durationMs: Long, val attemptJson: String)

@Serializable
data class BackupVocabulary(val id: String, val identity: String, val createdAt: String,
    val updatedAt: String, val revision: Long, val entryJson: String)

@Serializable
data class BackupMistakeSource(val id: String, val snapshotJson: String)
@Serializable
data class BackupMistake(val id: String, val sourceId: String, val entryJson: String)
@Serializable
data class BackupReviewDraft(val mistakeId: String, val draftId: String, val revision: Long,
    val updatedAt: String, val draftJson: String)
@Serializable
data class BackupReviewAttempt(val id: String, val mistakeId: String, val sequence: Long,
    val submittedAt: String, val correct: Double, val total: Double, val durationMs: Long, val attemptJson: String)

@Serializable
data class BackupSetDraft(val setId: String, val draftId: String, val revision: Long,
    val updatedAt: String, val draftJson: String, val snapshotJson: String)

@Serializable
data class BackupSetAttempt(val id: String, val setId: String, val title: String, val submittedAt: String,
    val correct: Double, val total: Double, val durationMs: Long, val attemptJson: String)

/** Frozen serialization for classifying pre-upgrade restore journals. */
@Serializable
data class LegacyBackupSnapshot(val drafts: List<BackupDraft>, val attempts: List<BackupAttempt>,
    val annotationVersions: List<BackupAnnotationVersion>, val annotations: List<BackupAnnotation>)

@Serializable
data class BackupV2Snapshot(val drafts: List<BackupDraft>, val attempts: List<BackupAttempt>,
    val annotationVersions: List<BackupAnnotationVersion>, val annotations: List<BackupAnnotation>,
    val setDrafts: List<BackupSetDraft>, val setAttempts: List<BackupSetAttempt>)

/** Frozen ten-category serialization used by format-3 journals and compatibility fixtures. */
@Serializable
data class BackupV3Snapshot(
    val drafts: List<BackupDraft>, val attempts: List<BackupAttempt>,
    val annotationVersions: List<BackupAnnotationVersion>, val annotations: List<BackupAnnotation>,
    val setDrafts: List<BackupSetDraft>, val setAttempts: List<BackupSetAttempt>,
    val mistakeSources: List<BackupMistakeSource>, val mistakes: List<BackupMistake>,
    val reviewDrafts: List<BackupReviewDraft>, val reviewAttempts: List<BackupReviewAttempt>,
)

/** Frozen eleven-category serialization for format-4 archives and journals. */
@Serializable
data class BackupV4Snapshot(
    val drafts: List<BackupDraft>, val attempts: List<BackupAttempt>,
    val annotationVersions: List<BackupAnnotationVersion>, val annotations: List<BackupAnnotation>,
    val setDrafts: List<BackupSetDraft>, val setAttempts: List<BackupSetAttempt>,
    val mistakeSources: List<BackupMistakeSource>, val mistakes: List<BackupMistake>,
    val reviewDrafts: List<BackupReviewDraft>, val reviewAttempts: List<BackupReviewAttempt>,
    val vocabulary: List<BackupVocabulary>,
)

/** Frozen thirteen-category serialization for format-5 journals. */
@Serializable
data class BackupV5Snapshot(
    val drafts: List<BackupDraft>, val attempts: List<BackupAttempt>,
    val annotationVersions: List<BackupAnnotationVersion>, val annotations: List<BackupAnnotation>,
    val setDrafts: List<BackupSetDraft>, val setAttempts: List<BackupSetAttempt>,
    val mistakeSources: List<BackupMistakeSource>, val mistakes: List<BackupMistake>,
    val reviewDrafts: List<BackupReviewDraft>, val reviewAttempts: List<BackupReviewAttempt>,
    val vocabulary: List<BackupVocabulary>, val dictationDrafts: List<BackupDictationDraft>,
    val dictationAttempts: List<BackupDictationAttempt>,
)

@Serializable
data class BackupSnapshot(
    val drafts: List<BackupDraft>, val attempts: List<BackupAttempt>,
    val annotationVersions: List<BackupAnnotationVersion>, val annotations: List<BackupAnnotation>,
    val setDrafts: List<BackupSetDraft> = emptyList(), val setAttempts: List<BackupSetAttempt> = emptyList(),
    val mistakeSources: List<BackupMistakeSource> = emptyList(), val mistakes: List<BackupMistake> = emptyList(),
    val reviewDrafts: List<BackupReviewDraft> = emptyList(), val reviewAttempts: List<BackupReviewAttempt> = emptyList(),
    val vocabulary: List<BackupVocabulary> = emptyList(),
    val dictationDrafts: List<BackupDictationDraft> = emptyList(),
    val dictationAttempts: List<BackupDictationAttempt> = emptyList(),
    val vocabularyStudy: List<VocabularyStudyRecord> = emptyList(),
) {
    fun counts() = BackupCounts(drafts.size, attempts.size, annotationVersions.size, annotations.size, setDrafts.size, setAttempts.size,
        mistakeSources.size, mistakes.size, reviewDrafts.size, reviewAttempts.size, vocabulary.size,
        dictationDrafts.size, dictationAttempts.size, vocabularyStudy.size)

    /** Only used for old archives and legacy journal comparison, never on ordinary startup. */
    fun backfillMistakes(): BackupSnapshot {
        require(mistakeSources.isEmpty() && mistakes.isEmpty() && reviewDrafts.isEmpty() && reviewAttempts.isEmpty())
        val collected = attempts.map { collectMistakes("passage", it.attemptJson) } +
            setAttempts.map { collectMistakes("set", it.attemptJson) }
        return copy(mistakeSources = collected.filter { it.entries.isNotEmpty() }.map {
            BackupMistakeSource(it.source.id, EvoJson.encodeToString(it.source)) },
            mistakes = collected.flatMap { it.entries }.map { BackupMistake(it.id, it.sourceId, EvoJson.encodeToString(it)) }).canonical()
    }

    /** Validate frozen data, never regrade or rewrite an original JSON snapshot. */
    fun validate() {
        fun unique(ids: List<String>) { require(ids.all { it.isNotBlank() } && ids.distinct().size == ids.size) }
        fun asset(value: ReadingAsset) {
            require(value.schemaVersion == 1 && value.id.isNotBlank() && value.questions.isNotEmpty())
            unique(value.questions.map { it.id })
        }
        fun draft(value: Draft, content: ReadingAsset) {
            require(value.id.isNotBlank() && value.assetId == content.id && value.revision >= 0 && value.durationMs >= 0)
            Instant.parse(value.startedAt)
            val ids = content.questions.map { it.id }.toSet()
            require(value.answers.keys.all { it in ids } && value.marked.all { it in ids })
            require(value.currentQuestionId.isEmpty() || value.currentQuestionId in ids)
            require(value.pane in setOf("passage", "questions"))
            require(listOf(value.passageIndex, value.passageOffset, value.questionIndex, value.questionOffset).all { it >= 0 })
        }
        unique(drafts.map { it.assetId }); unique(drafts.map { it.draftId })
        unique(attempts.map { it.id }); unique(annotationVersions.map { it.id }); unique(annotations.map { it.id })
        require(drafts.none { row -> attempts.any { it.id == row.draftId } })
        drafts.forEach { row ->
            val content = EvoJson.decodeFromString<ReadingAsset>(row.assetJson)
            val value = EvoJson.decodeFromString<Draft>(row.draftJson)
            asset(content); draft(value, content); Instant.parse(row.updatedAt)
            require(row.assetId == content.id && row.draftId == value.id && row.revision == value.revision)
        }
        attempts.forEach { row ->
            val value = EvoJson.decodeFromString<Attempt>(row.attemptJson)
            asset(value.asset); draft(value.draft, value.asset); Instant.parse(row.submittedAt)
            require(row.id == value.id && row.id == value.draft.id && row.assetId == value.asset.id)
            require(row.title == value.asset.title && row.submittedAt == value.submittedAt && row.durationMs == value.draft.durationMs)
            require(row.correct.isFinite() && row.total.isFinite() && row.correct >= 0 && row.total >= row.correct)
            require(row.correct == value.score.correct && row.total == value.score.total)
        }
        val versions = annotationVersions.associate { row ->
            val content = EvoJson.decodeFromString<ReadingAsset>(row.assetJson)
            asset(content); Instant.parse(row.createdAt)
            require(row.assetId == content.id && row.title == content.title && row.id == AnnotationContent.versionId(content))
            row.id to content
        }
        val ranges = annotations.map { listOf(it.versionId, it.blockIndex, it.start, it.end) }
        require(ranges.distinct().size == ranges.size)
        annotations.forEach { row ->
            Instant.parse(row.createdAt); Instant.parse(row.updatedAt); require(row.revision >= 0)
            AnnotationContent.validate(requireNotNull(versions[row.versionId]), AnnotationAnchor(row.blockIndex, row.start, row.end, row.quote))
        }
        unique(setDrafts.map { it.setId }); unique(setDrafts.map { it.draftId }); unique(setAttempts.map { it.id })
        require(setDrafts.none { row -> setAttempts.any { it.id == row.draftId } })
        setDrafts.forEach { row ->
            val content = EvoJson.decodeFromString<ReadingSetSnapshot>(row.snapshotJson)
            val value = EvoJson.decodeFromString<SetDraft>(row.draftJson)
            value.validate(content); Instant.parse(row.updatedAt)
            require(row.setId == value.setId && row.draftId == value.id && row.revision == value.revision)
        }
        setAttempts.forEach { row ->
            val value = EvoJson.decodeFromString<SetAttempt>(row.attemptJson)
            value.validate()
            require(row.id == value.id && row.setId == value.draft.setId && row.title == value.snapshot.definition.title)
            require(row.submittedAt == value.submittedAt && row.durationMs == value.draft.durationMs)
            require(row.correct == value.correct && row.total == value.total)
        }
        unique(mistakeSources.map { it.id }); unique(mistakes.map { it.id })
        unique(reviewDrafts.map { it.mistakeId }); unique(reviewDrafts.map { it.draftId }); unique(reviewAttempts.map { it.id })
        val sources = mistakeSources.associate { row ->
            val value = EvoJson.decodeFromString<MistakeSourceSnapshot>(row.snapshotJson)
            value.validate(); require(row.id == value.id)
            row.id to value
        }
        val expectedEntries = sources.values.flatMap { collectMistakes(it.kind, it.attemptJson).entries }.associateBy { it.id }
        val entries = mistakes.associate { row ->
            val value = EvoJson.decodeFromString<MistakeEntry>(row.entryJson)
            require(row.id == value.id && row.sourceId == value.sourceId && value == expectedEntries[row.id])
            row.id to value
        }
        require(sources.keys == entries.values.map { it.sourceId }.toSet())
        require(reviewDrafts.none { row -> reviewAttempts.any { it.id == row.draftId } })
        reviewDrafts.forEach { row ->
            val value = EvoJson.decodeFromString<MistakeReviewDraft>(row.draftJson)
            val entry = requireNotNull(entries[row.mistakeId])
            value.validate(entry, sources.getValue(entry.sourceId)); Instant.parse(row.updatedAt)
            require(row.mistakeId == value.mistakeId && row.draftId == value.id && row.revision == value.practice.revision)
        }
        reviewAttempts.forEach { row ->
            val value = EvoJson.decodeFromString<MistakeReviewAttempt>(row.attemptJson)
            val entry = requireNotNull(entries[row.mistakeId])
            value.validate(entry, sources.getValue(entry.sourceId))
            require(row.id == value.id && row.mistakeId == value.mistakeId && row.sequence == value.sequence)
            require(row.submittedAt == value.submittedAt && row.correct == value.score.correct && row.total == value.score.total && row.durationMs == value.draft.practice.durationMs)
        }
        reviewAttempts.groupBy { it.mistakeId }.values.forEach { rows ->
            require(rows.map { it.sequence }.sorted() == (1L..rows.size.toLong()).toList())
        }
        unique(vocabulary.map { it.id }); unique(vocabulary.map { it.identity })
        vocabulary.forEach { row ->
            val value = EvoJson.decodeFromString<VocabularyEntry>(row.entryJson)
            value.validate()
            require(row.id == value.id && row.identity == value.identity && row.createdAt == value.createdAt &&
                row.updatedAt == value.updatedAt && row.revision == value.revision)
        }
        unique(dictationDrafts.map { it.id } + dictationAttempts.map { it.id })
        dictationDrafts.forEach { row ->
            val value = EvoJson.decodeFromString<DictationDraft>(row.draftJson)
            value.validate()
            require(row.id == value.id && row.revision == value.revision && row.updatedAt == value.updatedAt)
        }
        dictationAttempts.forEach { row ->
            val value = EvoJson.decodeFromString<DictationAttempt>(row.attemptJson)
            value.validate()
            require(row.id == value.id && row.submittedAt == value.submittedAt && row.correct == value.correct &&
                row.total == value.total && row.durationMs == value.draft.durationMs)
        }
        unique(vocabularyStudy.map { it.id })
        val vocabularyIds = vocabulary.map { it.id }.toSet()
        vocabularyStudy.forEach { row ->
            row.validate()
            require(row.entryId == null || row.entryId in vocabularyIds) { "Viewing references missing vocabulary" }
        }
    }
}

@Serializable
data class BackupManifest(
    val format: String = "evo-learning-backup", val formatVersion: Int = 6,
    val exportedAt: String, val applicationId: String, val versionName: String,
    val versionCode: Int, val databaseVersion: Int = 7,
    val counts: BackupCounts, val payloadSha256: String,
)

/** The container includes every learning table and excludes device settings. */
object BackupArchive {
    fun sha256(bytes: ByteArray): String = MessageDigest.getInstance("SHA-256").digest(bytes)
        .joinToString("") { "%02x".format(it.toInt() and 255) }

    fun write(file: File, snapshot: BackupSnapshot, exportedAt: String,
        applicationId: String, versionName: String, versionCode: Int): BackupManifest {
        snapshot.validate()
        Instant.parse(exportedAt)
        val payload = EvoJson.encodeToString(snapshot).toByteArray(Charsets.UTF_8)
        val manifest = BackupManifest(exportedAt = exportedAt, applicationId = applicationId,
            versionName = versionName, versionCode = versionCode, counts = snapshot.counts(), payloadSha256 = sha256(payload))
        ZipOutputStream(file.outputStream()).use { zip ->
            for ((name, bytes) in listOf("manifest.json" to EvoJson.encodeToString(manifest).toByteArray(Charsets.UTF_8), "learning-data.json" to payload)) {
                zip.putNextEntry(ZipEntry(name).apply { time = 0 })
                zip.write(bytes); zip.closeEntry()
            }
        }
        check(verify(file) == manifest)
        return manifest
    }

    /** Checks our generated archive; this is not an external-backup restore API. */
    fun verify(file: File): BackupManifest = ZipFile(file).use { zip ->
        val names = zip.entries().asSequence().map { it.name }.toList()
        require(names.size == 2 && names.toSet() == setOf("manifest.json", "learning-data.json"))
        val manifest = zip.getInputStream(zip.getEntry("manifest.json")).use { EvoJson.decodeFromString<BackupManifest>(it.readBytes().toString(Charsets.UTF_8)) }
        require(manifest.format == "evo-learning-backup" && manifest.formatVersion == 6 && manifest.databaseVersion == 7)
        Instant.parse(manifest.exportedAt)
        val bytes = zip.getInputStream(zip.getEntry("learning-data.json")).use { it.readBytes() }
        require(sha256(bytes) == manifest.payloadSha256)
        val snapshot = EvoJson.decodeFromString<BackupSnapshot>(bytes.toString(Charsets.UTF_8))
        snapshot.validate(); require(snapshot.counts() == manifest.counts)
        manifest
    }
}
