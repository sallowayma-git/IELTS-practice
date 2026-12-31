package org.ielts.evo.android.data

import java.io.File
import java.io.FilterInputStream
import java.io.InputStream
import java.io.InputStreamReader
import java.nio.charset.CodingErrorAction
import java.security.DigestInputStream
import java.security.MessageDigest
import java.time.Instant
import java.util.UUID
import java.util.zip.ZipFile
import java.util.zip.CRC32
import kotlinx.coroutines.*
import kotlinx.serialization.ExperimentalSerializationApi
import kotlinx.serialization.json.*
import org.ielts.evo.android.domain.*

data class PreparedRestore(val id: String, val file: File, val manifest: BackupManifest,
    val archiveSha256: String, val snapshot: BackupSnapshot)
data class RestorePreview(val manifest: BackupManifest, val local: LocalRestoreState, val targetCounts: BackupCounts = manifest.counts)

fun interface BackupSource { fun open(source: String): InputStream }
interface BackupImporter {
    suspend fun initialize()
    suspend fun prepare(source: String): PreparedRestore
    suspend fun verify(backup: PreparedRestore)
    suspend fun discard(backup: PreparedRestore)
}

/** External archives are never extracted, and provider metadata is never trusted. */
class FileBackupImporter(private val directory: File, private val source: BackupSource,
    private val applicationId: String) : BackupImporter {
    companion object {
        const val MAX_ARCHIVE_BYTES = 32L * 1024 * 1024
        const val MAX_MANIFEST_BYTES = 64L * 1024
        const val MAX_PAYLOAD_BYTES = 32L * 1024 * 1024
    }
    override suspend fun initialize() = withContext(Dispatchers.IO) {
        check(directory.isDirectory || directory.mkdirs())
        directory.listFiles()?.filter { it.isFile && it.name.startsWith("restore-") && it.extension == "zip" }
            ?.forEach { check(it.delete()) { "Could not remove interrupted import" } }
        Unit
    }

    override suspend fun prepare(source: String): PreparedRestore {
        var temporary: File? = null
        try { return withContext(Dispatchers.IO) {
            check(directory.isDirectory || directory.mkdirs())
            val id = UUID.randomUUID().toString()
            val file = File(directory, "restore-$id.zip").also { temporary = it }
            this@FileBackupImporter.source.open(source).use { input -> file.outputStream().use { output ->
                limited(input, MAX_ARCHIVE_BYTES).use { bounded ->
                    val buffer = ByteArray(DEFAULT_BUFFER_SIZE)
                    while (true) {
                        currentCoroutineContext().ensureActive()
                        val size = bounded.read(buffer)
                        if (size < 0) break
                        output.write(buffer, 0, size)
                    }
                }
            } }
            val parsed = parse(file, applicationId)
            PreparedRestore(id, file, parsed.first, fileDigest(file), parsed.second)
        } } catch (error: Throwable) {
            withContext(NonCancellable + Dispatchers.IO) { temporary?.delete() }
            if (error is CancellationException) throw error
            if (error is BackupImportException) throw error
            throw BackupImportException("备份无法读取或内容无效，请重新选择完整的备份文件。", error)
        }
    }

    override suspend fun verify(backup: PreparedRestore) = withContext(Dispatchers.IO) {
        check(backup.file.parentFile?.canonicalFile == directory.canonicalFile)
        check(backup.file.length() <= MAX_ARCHIVE_BYTES)
        check(fileDigest(backup.file) == backup.archiveSha256) { "Staged backup changed" }
        Unit
    }
    override suspend fun discard(backup: PreparedRestore) = withContext(Dispatchers.IO) {
        check(backup.file.parentFile?.canonicalFile == directory.canonicalFile)
        check(!backup.file.exists() || backup.file.delete()) { "Could not remove staged backup" }
    }
}

internal fun limited(input: InputStream, maximum: Long): InputStream = object : FilterInputStream(input) {
    private var consumed = 0L
    private fun count(size: Int): Int {
        if (size > 0) consumed += size
        if (consumed > maximum) throw BackupImportException("备份超过当前恢复大小上限，请保留原文件。")
        return size
    }
    override fun read(): Int = super.read().also { if (it >= 0) count(1) }
    override fun read(bytes: ByteArray, offset: Int, length: Int): Int = count(`in`.read(bytes, offset, length))
}

internal fun fileDigest(file: File): String = file.inputStream().use { input ->
    val digest = MessageDigest.getInstance("SHA-256")
    DigestInputStream(input, digest).use { stream ->
        val buffer = ByteArray(DEFAULT_BUFFER_SIZE)
        while (stream.read(buffer) >= 0) { /* bounded archive, no allocation proportional to its size */ }
    }
    digest.digest().joinToString("") { "%02x".format(it.toInt() and 255) }
}

@OptIn(ExperimentalSerializationApi::class)
private suspend fun parse(file: File, applicationId: String): Pair<BackupManifest, BackupSnapshot> = ZipFile(file).use { zip ->
    require(zip.size() == 2)
    val names = zip.entries().asSequence().map { it.name }.toList()
    require(names.toSet() == setOf("manifest.json", "learning-data.json"))
    val manifestBytes = verifiedEntry(zip, "manifest.json", FileBackupImporter.MAX_MANIFEST_BYTES).use { it.readBytes() }
    val decoder = Charsets.UTF_8.newDecoder().onMalformedInput(CodingErrorAction.REPORT).onUnmappableCharacter(CodingErrorAction.REPORT)
    val envelope = EvoJson.parseToJsonElement(decoder.decode(java.nio.ByteBuffer.wrap(manifestBytes)).toString()).jsonObject
    require(envelope.keys == setOf("format", "formatVersion", "exportedAt", "applicationId", "versionName", "versionCode", "databaseVersion", "counts", "payloadSha256"))
    val version = envelope["formatVersion"]?.jsonPrimitive?.intOrNull
    val databaseVersion = envelope["databaseVersion"]?.jsonPrimitive?.intOrNull
    if (envelope["format"]?.jsonPrimitive?.content != "evo-learning-backup" ||
        (version to databaseVersion) !in setOf(1 to 2, 2 to 3, 3 to 4, 4 to 5, 5 to 6, 6 to 7))
        throw BackupImportException("此备份格式或数据库版本不受支持，支持格式 1／数据库 2、格式 2／数据库 3、格式 3／数据库 4、格式 4／数据库 5、格式 5／数据库 6、格式 6／数据库 7。")
    requireNotNull(version)
    val categories = setOf("drafts", "attempts", "annotationVersions", "annotations") +
        (if (version != 1) setOf("setDrafts", "setAttempts") else emptySet()) +
        (if (version >= 3) setOf("mistakeSources", "mistakes", "reviewDrafts", "reviewAttempts") else emptySet()) +
        (if (version >= 4) setOf("vocabulary") else emptySet()) +
        (if (version >= 5) setOf("dictationDrafts", "dictationAttempts") else emptySet()) +
        (if (version == 6) setOf("vocabularyStudy") else emptySet())
    require(envelope.getValue("counts").jsonObject.keys == categories)
    val manifest = EvoJson.decodeFromJsonElement<BackupManifest>(envelope)
    if (manifest.applicationId != applicationId) throw BackupImportException("此备份来自其他应用包，不能恢复到当前应用。")
    require(manifest.versionName.isNotBlank() && manifest.versionCode > 0)
    Instant.parse(manifest.exportedAt)
    require(manifest.payloadSha256.matches(Regex("[0-9a-f]{64}")))
    require(listOf(manifest.counts.drafts, manifest.counts.attempts, manifest.counts.annotations, manifest.counts.annotationVersions,
        manifest.counts.setDrafts, manifest.counts.setAttempts, manifest.counts.mistakeSources, manifest.counts.mistakes,
        manifest.counts.reviewDrafts, manifest.counts.reviewAttempts, manifest.counts.vocabulary,
        manifest.counts.dictationDrafts, manifest.counts.dictationAttempts, manifest.counts.vocabularyStudy).all { it >= 0 })
    val digest = MessageDigest.getInstance("SHA-256")
    // Verify every uncompressed byte before deserializing, including trailing bytes.
    verifiedEntry(zip, "learning-data.json", FileBackupImporter.MAX_PAYLOAD_BYTES).use { raw ->
        val utf8 = Charsets.UTF_8.newDecoder().onMalformedInput(CodingErrorAction.REPORT).onUnmappableCharacter(CodingErrorAction.REPORT)
        InputStreamReader(DigestInputStream(raw, digest), utf8).use { reader ->
            val buffer = CharArray(DEFAULT_BUFFER_SIZE)
            while (reader.read(buffer) >= 0) { currentCoroutineContext().ensureActive() }
        }
    }
    require(digest.digest().joinToString("") { "%02x".format(it.toInt() and 255) } == manifest.payloadSha256)
    val payload = zip.getInputStream(zip.getEntry("learning-data.json")).use {
        EvoJson.parseToJsonElement(limited(it, FileBackupImporter.MAX_PAYLOAD_BYTES).readBytes().toString(Charsets.UTF_8)).jsonObject
    }
    require(payload.keys == categories)
    val snapshot = EvoJson.decodeFromJsonElement<BackupSnapshot>(payload)
    snapshot.validate()
    require(snapshot.counts() == manifest.counts)
    manifest to (if (version >= 3) snapshot.canonical() else snapshot.backfillMistakes()).also { it.validate() }
}

private fun verifiedEntry(zip: ZipFile, name: String, maximum: Long): InputStream {
    val entry = requireNotNull(zip.getEntry(name))
    require(!entry.isDirectory)
    return object : FilterInputStream(limited(zip.getInputStream(entry), maximum)) {
        private val crc = CRC32()
        private var length = 0L
        private fun end() { require(length == entry.size && crc.value == entry.crc) { "Damaged ZIP entry" } }
        override fun read(): Int = `in`.read().also {
            if (it < 0) end() else { crc.update(it); length++ }
        }
        override fun read(bytes: ByteArray, offset: Int, count: Int): Int = `in`.read(bytes, offset, count).also {
            if (it < 0) end() else { crc.update(bytes, offset, it); length += it }
        }
    }
}
