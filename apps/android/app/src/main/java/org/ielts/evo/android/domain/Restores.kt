package org.ielts.evo.android.domain

import java.io.OutputStream
import java.security.DigestOutputStream
import java.security.MessageDigest
import kotlinx.serialization.ExperimentalSerializationApi
import kotlinx.serialization.json.encodeToStream

fun BackupSnapshotV1.canonical() = copy(drafts = drafts.sortedBy { it.assetId }, attempts = attempts.sortedBy { it.id },
    annotationVersions = annotationVersions.sortedBy { it.id }, annotations = annotations.sortedBy { it.id })

@OptIn(ExperimentalSerializationApi::class)
fun BackupSnapshotV1.fingerprint(): String {
    val digest = MessageDigest.getInstance("SHA-256")
    val sink = object : OutputStream() {
        override fun write(value: Int) {}
        override fun write(bytes: ByteArray, offset: Int, length: Int) {}
    }
    DigestOutputStream(sink, digest).use { EvoJson.encodeToStream(canonical(), it) }
    return digest.digest().joinToString("") { "%02x".format(it.toInt() and 255) }
}

data class LocalRestoreState(val counts: BackupCounts, val fingerprint: String)
fun BackupSnapshotV1.localState() = LocalRestoreState(counts(), fingerprint())

class StaleRestorePreview(val current: LocalRestoreState) : IllegalStateException("Local learning data changed")
class BackupImportException(message: String, cause: Throwable? = null) : IllegalArgumentException(message, cause)
