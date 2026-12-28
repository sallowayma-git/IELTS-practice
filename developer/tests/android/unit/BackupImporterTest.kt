package org.ielts.evo.android

import java.io.ByteArrayInputStream
import java.io.ByteArrayOutputStream
import java.io.File
import java.io.IOException
import java.io.InputStream
import java.nio.file.Files
import java.util.zip.ZipEntry
import java.util.zip.ZipOutputStream
import kotlinx.coroutines.*
import kotlinx.serialization.encodeToString
import org.ielts.evo.android.data.*
import org.ielts.evo.android.domain.*
import org.junit.Assert.*
import org.junit.Test

class BackupImporterTest {
    private fun text(name: String) = javaClass.classLoader!!.getResourceAsStream(name)!!.bufferedReader().use { it.readText() }
    private fun fixture() = EvoJson.decodeFromString<BackupSnapshot>(text("backup-v1-learning-data.json"))
    private val appId = "org.ielts.evo.android.debug"
    private fun archive(payload: String = text("backup-v1-learning-data.json"),
        manifest: String = text("backup-v1-manifest.json"), payloadName: String = "learning-data.json"): ByteArray {
        val result = ByteArrayOutputStream()
        ZipOutputStream(result).use { zip ->
            for ((name, value) in listOf("manifest.json" to manifest, payloadName to payload)) {
                zip.putNextEntry(ZipEntry(name)); zip.write(value.toByteArray()); zip.closeEntry()
            }
        }
        return result.toByteArray()
    }
    private fun manifest(snapshot: BackupSnapshot, payload: String = EvoJson.encodeToString(snapshot)) =
        EvoJson.encodeToString(BackupManifest(exportedAt = "2026-12-23T00:02:00Z", applicationId = appId,
            versionName = "0.2.0-beta.3", versionCode = 4, counts = snapshot.counts(), payloadSha256 = BackupArchive.sha256(payload.toByteArray())))
    private fun exercise(bytes: ByteArray = archive(), test: suspend (FileBackupImporter, File) -> Unit) = runBlocking {
        val directory = Files.createTempDirectory("evo-import-test").toFile()
        try {
            val importer = FileBackupImporter(directory, BackupSource { ByteArrayInputStream(bytes) }, appId)
            importer.initialize(); test(importer, directory)
        } finally { directory.listFiles()?.forEach { it.delete() }; directory.delete() }
    }
    private suspend fun rejected(block: suspend () -> Unit) {
        var rejected = false
        try { block() } catch (_: IllegalArgumentException) { rejected = true }
        assertTrue("Expected rejected external backup", rejected)
    }

    @Test fun acceptedV1FixturePreservesEveryRawColumnAndIndependentFingerprint() = exercise { importer, directory ->
        val backup = importer.prepare("source")
        assertEquals(fixture().backfillMistakes(), backup.snapshot)
        assertEquals("0.2.0-beta.3", backup.manifest.versionName)
        assertEquals(4, backup.manifest.versionCode)
        assertEquals(fixture().backfillMistakes().fingerprint(), backup.snapshot.fingerprint())
        assertEquals(fixture().counts(), backup.manifest.counts)
        assertEquals(0, backup.snapshot.counts().mistakes) // The original v1 fixture is fully correct.
        importer.verify(backup); importer.discard(backup)
        assertTrue(directory.listFiles()!!.isEmpty())
    }
    @Test fun emptySnapshotIsAValidExplicitReplacement() {
        val empty = BackupSnapshot(emptyList(), emptyList(), emptyList(), emptyList())
        exercise(archive(EvoJson.encodeToString(empty), manifest(empty))) { importer, _ ->
            assertEquals(BackupCounts(0, 0, 0, 0), importer.prepare("empty").snapshot.counts())
        }
    }
    @Test fun versionsPackageMissingFieldsAndCountsRejectBeforePreview() {
        val original = text("backup-v1-manifest.json")
        val malformed = listOf(original.replace("\"formatVersion\":1", "\"formatVersion\":2"),
            original.replace("\"databaseVersion\":2", "\"databaseVersion\":3"),
            original.replace(appId, "another.app"), original.replace("\"formatVersion\":1,", ""),
            original.replace("\"drafts\":1", "\"drafts\":2"), original.replace("\"annotations\":1", "\"annotations\":-1"))
        for (value in malformed) exercise(archive(manifest = value)) { importer, directory ->
            rejected { importer.prepare("invalid") }; assertTrue(directory.listFiles()!!.isEmpty())
        }
    }
    @Test fun corruptChecksumInvalidZipAndUnexpectedEntriesReject() {
        for (value in listOf(archive(payload = "{}"), byteArrayOf(1, 2, 3), archive(payloadName = "../learning-data.json"),
            archive(payloadName = "manifest.json/extra"))) exercise(value) { importer, _ -> rejected { importer.prepare("invalid") } }
    }
    @Test fun validChecksumDoesNotPermitInvalidRelationsOrDuplicates() {
        val data = fixture()
        val invalid = listOf(data.copy(annotationVersions = emptyList()),
            data.copy(drafts = data.drafts + data.drafts),
            data.copy(annotations = data.annotations.map { it.copy(quote = "wrong") }),
            data.copy(attempts = data.attempts.map { it.copy(attemptJson = "{}") }))
        for (value in invalid) exercise(archive(EvoJson.encodeToString(value), manifest(value))) { importer, _ ->
            rejected { importer.prepare("invalid") }
        }
    }
    @Test fun actualManifestAndDecompressedPayloadLimitsAreEnforced() {
        val original = text("backup-v1-manifest.json")
        exercise(archive(manifest = original.padEnd(FileBackupImporter.MAX_MANIFEST_BYTES.toInt(), ' '))) { importer, _ ->
            assertEquals(fixture().backfillMistakes(), importer.prepare("exact-manifest-limit").snapshot)
        }
        exercise(archive(manifest = " ".repeat(FileBackupImporter.MAX_MANIFEST_BYTES.toInt() + 1))) { importer, _ ->
            rejected { importer.prepare("large-manifest") }
        }
        val payload = " ".repeat(FileBackupImporter.MAX_PAYLOAD_BYTES.toInt() + 1)
        exercise(archive(payload, manifest(fixture(), payload))) { importer, _ -> rejected { importer.prepare("compressed-large-payload") } }
    }
    @Test fun eachReadLimitIsInclusiveAndDoesNotTrustAvailable() {
        for (maximum in listOf(FileBackupImporter.MAX_ARCHIVE_BYTES, FileBackupImporter.MAX_MANIFEST_BYTES, FileBackupImporter.MAX_PAYLOAD_BYTES)) {
            fun source(length: Long) = object : InputStream() {
                var remaining = length
                override fun available() = 0
                override fun read(): Int = if (remaining-- > 0) 0 else -1
                override fun read(bytes: ByteArray, offset: Int, length: Int): Int {
                    if (remaining <= 0) return -1
                    val size = minOf(remaining, length.toLong()).toInt(); remaining -= size; return size
                }
            }
            fun consume(length: Long) = limited(source(length), maximum).use { input ->
                var actual = 0L; val buffer = ByteArray(8192)
                while (true) { val count = input.read(buffer); if (count < 0) break; actual += count }
                actual
            }
            assertEquals(maximum, consume(maximum))
            try { consume(maximum + 1); fail("Limit must reject one extra byte") } catch (_: BackupImportException) { }
        }
    }
    @Test fun archiveLimitCountsProviderBytesAndReadFailuresCleanStaging() = runBlocking {
        val directory = Files.createTempDirectory("evo-import-limit").toFile()
        try {
            val source = BackupSource { object : InputStream() {
                var remaining = FileBackupImporter.MAX_ARCHIVE_BYTES + 1
                override fun read(): Int = if (remaining-- > 0) 0 else -1
                override fun read(bytes: ByteArray, offset: Int, length: Int): Int {
                    if (remaining <= 0) return -1
                    val count = minOf(length.toLong(), remaining).toInt()
                    bytes.fill(0, offset, offset + count); remaining -= count; return count
                }
            } }
            rejected { FileBackupImporter(directory, source, appId).prepare("large") }
            rejected { FileBackupImporter(directory, BackupSource { throw IOException("provider offline") }, appId).prepare("missing") }
            assertTrue(directory.listFiles()!!.isEmpty())
        } finally { directory.listFiles()?.forEach { it.delete() }; directory.delete() }
    }
    @Test fun stagedChangesCannotBeAppliedAndStartupCleansOnlyOwnedFiles() = exercise { importer, directory ->
        val backup = importer.prepare("file")
        backup.file.appendText("changed")
        var failed = false
        try { importer.verify(backup) } catch (_: IllegalStateException) { failed = true }
        assertTrue(failed)
        val unrelated = File(directory, "keep.txt").apply { writeText("keep") }
        importer.initialize()
        assertEquals(listOf(unrelated), directory.listFiles()!!.toList())
    }
    @Test fun cancelledReadRemovesPartialArchive() = runBlocking {
        val directory = Files.createTempDirectory("evo-import-cancel").toFile()
        val entered = CompletableDeferred<Unit>(); val resume = CompletableDeferred<Unit>()
        try {
            val importer = FileBackupImporter(directory, BackupSource { object : ByteArrayInputStream(archive()) {
                override fun read(bytes: ByteArray, offset: Int, length: Int): Int {
                    entered.complete(Unit); runBlocking { resume.await() }; return super.read(bytes, offset, length)
                }
            } }, appId)
            val job = launch { importer.prepare("slow") }
            entered.await(); job.cancel(); resume.complete(Unit); job.join()
            assertTrue(directory.listFiles()!!.isEmpty())
        } finally { resume.complete(Unit); directory.listFiles()?.forEach { it.delete() }; directory.delete() }
    }
    @Test fun fingerprintsIgnoreRowOrderingButRetainOriginalSnapshotBytes() {
        val data = fixture()
        assertEquals(data.fingerprint(), data.copy(annotationVersions = data.annotationVersions.reversed()).fingerprint())
        assertNotEquals(data.fingerprint(), data.copy(drafts = data.drafts.map { it.copy(draftJson = it.draftJson + " ") }).fingerprint())
    }
}
