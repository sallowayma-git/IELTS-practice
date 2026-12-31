package org.ielts.evo.android.domain

import java.io.OutputStream
import java.security.DigestOutputStream
import java.security.MessageDigest
import kotlinx.serialization.ExperimentalSerializationApi
import kotlinx.serialization.json.encodeToStream

fun BackupSnapshot.canonical() = copy(drafts = drafts.sortedBy { it.assetId }, attempts = attempts.sortedBy { it.id },
    annotationVersions = annotationVersions.sortedBy { it.id }, annotations = annotations.sortedBy { it.id },
    setDrafts = setDrafts.sortedBy { it.setId }, setAttempts = setAttempts.sortedBy { it.id },
    mistakeSources = mistakeSources.sortedBy { it.id }, mistakes = mistakes.sortedBy { it.id },
    reviewDrafts = reviewDrafts.sortedBy { it.mistakeId }, reviewAttempts = reviewAttempts.sortedBy { it.id }, vocabulary = vocabulary.sortedBy { it.id },
    dictationDrafts = dictationDrafts.sortedBy { it.id }, dictationAttempts = dictationAttempts.sortedBy { it.id },
    vocabularyStudy = vocabularyStudy.sortedBy { it.id })

@OptIn(ExperimentalSerializationApi::class)
fun BackupSnapshot.fingerprint(): String {
    val digest = MessageDigest.getInstance("SHA-256")
    val sink = object : OutputStream() {
        override fun write(value: Int) {}
        override fun write(bytes: ByteArray, offset: Int, length: Int) {}
    }
    DigestOutputStream(sink, digest).use { EvoJson.encodeToStream(canonical(), it) }
    return digest.digest().joinToString("") { "%02x".format(it.toInt() and 255) }
}

fun BackupSnapshot.legacyFingerprint(): String? {
    if (!emptyDictation() || vocabulary.isNotEmpty() || setDrafts.isNotEmpty() || setAttempts.isNotEmpty() || !legacyReviewState()) return null
    val value = canonical()
    return BackupArchive.sha256(EvoJson.encodeToString(LegacyBackupSnapshot.serializer(),
        LegacyBackupSnapshot(value.drafts, value.attempts, value.annotationVersions, value.annotations)).toByteArray(Charsets.UTF_8))
}

private fun BackupSnapshot.legacyReviewState(): Boolean {
    val base = copy(mistakeSources = emptyList(), mistakes = emptyList(), reviewDrafts = emptyList(), reviewAttempts = emptyList())
    return canonical() == base.backfillMistakes()
}

fun BackupSnapshot.version2Fingerprint(): String? {
    if (!emptyDictation() || vocabulary.isNotEmpty() || !legacyReviewState()) return null
    val value = canonical()
    return BackupArchive.sha256(EvoJson.encodeToString(BackupV2Snapshot.serializer(), BackupV2Snapshot(value.drafts,
        value.attempts, value.annotationVersions, value.annotations, value.setDrafts, value.setAttempts)).toByteArray(Charsets.UTF_8))
}

fun BackupSnapshot.version3Fingerprint(): String? {
    if (!emptyDictation() || vocabulary.isNotEmpty()) return null
    val value = canonical()
    return BackupArchive.sha256(EvoJson.encodeToString(BackupV3Snapshot.serializer(), BackupV3Snapshot(value.drafts,
        value.attempts, value.annotationVersions, value.annotations, value.setDrafts, value.setAttempts,
        value.mistakeSources, value.mistakes, value.reviewDrafts, value.reviewAttempts)).toByteArray(Charsets.UTF_8))
}

private fun BackupSnapshot.emptyDictation() = vocabularyStudy.isEmpty() && dictationDrafts.isEmpty() && dictationAttempts.isEmpty()

fun BackupSnapshot.version4Snapshot(): BackupV4Snapshot {
    val value = canonical()
    return BackupV4Snapshot(value.drafts, value.attempts, value.annotationVersions, value.annotations,
        value.setDrafts, value.setAttempts, value.mistakeSources, value.mistakes, value.reviewDrafts, value.reviewAttempts, value.vocabulary)
}
fun BackupSnapshot.version4Fingerprint(): String? = if (!emptyDictation()) null else
    BackupArchive.sha256(EvoJson.encodeToString(BackupV4Snapshot.serializer(), version4Snapshot()).toByteArray(Charsets.UTF_8))

fun BackupSnapshot.version5Snapshot(): BackupV5Snapshot {
    val value = canonical()
    return BackupV5Snapshot(value.drafts, value.attempts, value.annotationVersions, value.annotations,
        value.setDrafts, value.setAttempts, value.mistakeSources, value.mistakes, value.reviewDrafts, value.reviewAttempts,
        value.vocabulary, value.dictationDrafts, value.dictationAttempts)
}
fun BackupSnapshot.version5Fingerprint(): String? = if (vocabularyStudy.isNotEmpty()) null else
    BackupArchive.sha256(EvoJson.encodeToString(BackupV5Snapshot.serializer(), version5Snapshot()).toByteArray(Charsets.UTF_8))

data class LocalRestoreState(val counts: BackupCounts, val fingerprint: String, val legacyFingerprint: String? = null,
    val version2Fingerprint: String? = null, val version3Fingerprint: String? = null, val version4Fingerprint: String? = null,
    val version5Fingerprint: String? = null) {
    fun forVersion(version: Int): String? = when (version) {
        1 -> legacyFingerprint; 2 -> version2Fingerprint; 3 -> version3Fingerprint; 4 -> version4Fingerprint; 5 -> version5Fingerprint; 6 -> fingerprint; else -> null
    }
}
fun BackupSnapshot.localState() = LocalRestoreState(counts(), fingerprint(), legacyFingerprint(), version2Fingerprint(), version3Fingerprint(), version4Fingerprint(), version5Fingerprint())

class StaleRestorePreview(val current: LocalRestoreState) : IllegalStateException("Local learning data changed")
class BackupImportException(message: String, cause: Throwable? = null) : IllegalArgumentException(message, cause)
