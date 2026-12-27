package org.ielts.evo.android.domain

import java.io.OutputStream
import java.security.DigestOutputStream
import java.security.MessageDigest
import kotlinx.serialization.ExperimentalSerializationApi
import kotlinx.serialization.json.encodeToStream

fun BackupSnapshot.canonical() = copy(drafts = drafts.sortedBy { it.assetId }, attempts = attempts.sortedBy { it.id },
    annotationVersions = annotationVersions.sortedBy { it.id }, annotations = annotations.sortedBy { it.id },
    setDrafts = setDrafts.sortedBy { it.setId }, setAttempts = setAttempts.sortedBy { it.id })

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
    if (setDrafts.isNotEmpty() || setAttempts.isNotEmpty()) return null
    val value = canonical()
    return BackupArchive.sha256(EvoJson.encodeToString(LegacyBackupSnapshot.serializer(),
        LegacyBackupSnapshot(value.drafts, value.attempts, value.annotationVersions, value.annotations)).toByteArray(Charsets.UTF_8))
}

data class LocalRestoreState(val counts: BackupCounts, val fingerprint: String, val legacyFingerprint: String? = null)
fun BackupSnapshot.localState() = LocalRestoreState(counts(), fingerprint(), legacyFingerprint())

class StaleRestorePreview(val current: LocalRestoreState) : IllegalStateException("Local learning data changed")
class BackupImportException(message: String, cause: Throwable? = null) : IllegalArgumentException(message, cause)
