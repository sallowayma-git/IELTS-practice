package org.ielts.evo.android.data

import android.content.ContentResolver
import android.net.Uri
import java.io.File
import java.io.InputStream
import java.io.OutputStream
import java.security.MessageDigest
import java.time.Instant
import java.time.ZoneOffset
import java.time.format.DateTimeFormatter
import java.util.UUID
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.NonCancellable
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext
import org.ielts.evo.android.domain.*

data class PreparedBackup(val id: String, val displayName: String, val file: File,
    val manifest: BackupManifestV1, val sha256: String, val bytes: Long)

interface BackupDestination {
    fun openOutput(destination: String): OutputStream
    fun openInput(destination: String): InputStream
}

class DocumentBackupDestination(private val resolver: ContentResolver) : BackupDestination {
    override fun openOutput(destination: String): OutputStream =
        requireNotNull(resolver.openOutputStream(Uri.parse(destination), "wt")) { "Document provider unavailable" }
    override fun openInput(destination: String): InputStream =
        requireNotNull(resolver.openInputStream(Uri.parse(destination))) { "Document provider unavailable" }
}

interface BackupExporter {
    suspend fun initialize() {}
    suspend fun prepare(snapshot: BackupSnapshotV1): PreparedBackup
    suspend fun save(backup: PreparedBackup, destination: String)
    suspend fun discard(backup: PreparedBackup)
}

class FileBackupExporter(
    private val directory: File,
    private val destination: BackupDestination,
    private val applicationId: String,
    private val versionName: String,
    private val versionCode: Int,
    private val now: () -> Instant = Instant::now,
) : BackupExporter {
    private val initialization = Mutex()
    private var initialized = false

    override suspend fun initialize() = withContext(Dispatchers.IO) {
        initialization.withLock {
            if (!initialized) {
                check(directory.isDirectory || directory.mkdirs())
                // This dedicated private directory contains only this exporter's temporary files.
                directory.listFiles()?.filter { it.isFile && it.name.startsWith("backup-") && it.extension == "zip" }
                    ?.forEach { check(it.delete()) { "Could not remove interrupted backup" } }
                initialized = true
            }
        }
    }

    override suspend fun prepare(snapshot: BackupSnapshotV1): PreparedBackup {
        var temporary: File? = null
        try { return withContext(Dispatchers.IO) {
            initialize()
            val time = now()
            val id = UUID.randomUUID().toString()
            val file = File.createTempFile("backup-", ".zip", directory).also { temporary = it }
            val manifest = BackupArchive.write(file, snapshot, time.toString(), applicationId, versionName, versionCode)
            val digest = file.inputStream().use { digest(it) }
            currentCoroutineContext().ensureActive()
            val stamp = DateTimeFormatter.ofPattern("yyyyMMdd'T'HHmmss'Z'").withZone(ZoneOffset.UTC).format(time)
            PreparedBackup(id, "IELTS-EVO-learning-backup-$stamp-$id.zip", file, manifest, digest.first, digest.second)
        } } catch (error: Throwable) {
            // Also covers cancellation while returning from the IO dispatcher.
            withContext(NonCancellable + Dispatchers.IO) { temporary?.delete() }
            throw error
        }
    }

    override suspend fun save(backup: PreparedBackup, destination: String) = withContext(Dispatchers.IO) {
        check(backup.file.parentFile?.canonicalFile == directory.canonicalFile)
        check(backup.file.inputStream().use { digest(it) } == (backup.sha256 to backup.bytes))
        this@FileBackupExporter.destination.openOutput(destination).use { output ->
            backup.file.inputStream().use { input ->
                val buffer = ByteArray(DEFAULT_BUFFER_SIZE)
                while (true) {
                    currentCoroutineContext().ensureActive()
                    val count = input.read(buffer)
                    if (count < 0) break
                    output.write(buffer, 0, count)
                }
            }
            output.flush()
        }
        // Closing and reading the provider's bytes are part of the success contract.
        val actual = this@FileBackupExporter.destination.openInput(destination).use { digest(it) }
        check(actual == (backup.sha256 to backup.bytes)) { "Destination verification failed" }
    }

    private suspend fun digest(input: InputStream): Pair<String, Long> {
        val digest = MessageDigest.getInstance("SHA-256")
        val buffer = ByteArray(DEFAULT_BUFFER_SIZE)
        var length = 0L
        while (true) {
            currentCoroutineContext().ensureActive()
            val count = input.read(buffer)
            if (count < 0) break
            digest.update(buffer, 0, count); length += count
        }
        return digest.digest().joinToString("") { "%02x".format(it.toInt() and 255) } to length
    }

    override suspend fun discard(backup: PreparedBackup) = withContext(Dispatchers.IO) {
        check(backup.file.parentFile?.canonicalFile == directory.canonicalFile)
        check(!backup.file.exists() || backup.file.delete()) { "Could not remove temporary backup" }
    }
}
