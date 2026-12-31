package org.ielts.evo.android

import java.io.File
import java.nio.file.Files
import java.util.zip.ZipEntry
import java.util.zip.ZipOutputStream
import kotlinx.coroutines.runBlocking
import kotlinx.serialization.encodeToString
import kotlinx.serialization.json.*
import org.ielts.evo.android.data.*
import org.ielts.evo.android.domain.*
import org.junit.Assert.*
import org.junit.Test

class BackupV4Test {
    private val empty = BackupSnapshot(emptyList(), emptyList(), emptyList(), emptyList())
    private fun fixture(): BackupSnapshot {
        val value = VocabularyEntry("5e8728c0-f636-4b84-afd3-fc03ea4a6245", "custom-word", "自定义\n释义", "笔记 😀",
            createdAt = "2026-12-29T00:00:00Z", updatedAt = "2026-12-29T00:01:00Z", revision = 6)
        return empty.copy(vocabulary = listOf(BackupVocabulary(value.id, value.identity, value.createdAt,
            value.updatedAt, value.revision, "\n " + EvoJson.encodeToString(value) + " \n")))
    }
    private fun exercise(block: suspend (File) -> Unit) = runBlocking {
        val dir = Files.createTempDirectory("backup-v4").toFile()
        try { block(dir) } finally { dir.walkBottomUp().forEach { it.delete() } }
    }
    @Test fun currentFormatPreservesVocabularyRawJsonWithoutDictionaryAccess() = exercise { dir ->
        val source = fixture(); val file = File(dir, "v4.zip")
        val manifest = BackupArchive.write(file, source, "2026-12-29T01:00:00Z", "test", "0.3.0-beta.3", 10)
        assertEquals(6, manifest.formatVersion); assertEquals(7, manifest.databaseVersion)
        assertEquals(1, manifest.counts.vocabulary)
        val importer = FileBackupImporter(File(dir, "staging"), BackupSource { file.inputStream() }, "test")
        assertEquals(source, importer.prepare("file").snapshot)
    }
    @Test fun originalFormatThreeHasNoVocabularyAndFrozenFingerprintIsIndependent() = exercise { dir ->
        val old = BackupV3Snapshot(emptyList(), emptyList(), emptyList(), emptyList(), emptyList(), emptyList(), emptyList(), emptyList(), emptyList(), emptyList())
        val payload = EvoJson.encodeToString(old).toByteArray()
        val manifest = BackupManifest(formatVersion = 3, databaseVersion = 4, exportedAt = "2026-12-28T00:00:00Z",
            applicationId = "test", versionName = "0.3.0-beta.2", versionCode = 9, counts = empty.counts(), payloadSha256 = BackupArchive.sha256(payload))
        val document = EvoJson.encodeToJsonElement(manifest).jsonObject
        val envelope = JsonObject(document + ("counts" to JsonObject(document.getValue("counts").jsonObject - setOf("vocabulary", "dictationDrafts", "dictationAttempts", "vocabularyStudy"))))
        val file = File(dir, "v3.zip")
        ZipOutputStream(file.outputStream()).use { zip ->
            for ((name, bytes) in listOf("manifest.json" to envelope.toString().toByteArray(), "learning-data.json" to payload)) {
                zip.putNextEntry(ZipEntry(name)); zip.write(bytes); zip.closeEntry()
            }
        }
        val restored = FileBackupImporter(File(dir, "staging"), BackupSource { file.inputStream() }, "test").prepare("old")
        assertEquals(empty, restored.snapshot)
        assertEquals(BackupArchive.sha256(payload), empty.version3Fingerprint())
        assertNotEquals(empty.fingerprint(), empty.version3Fingerprint())
        assertNull(fixture().legacyFingerprint()); assertNull(fixture().version2Fingerprint()); assertNull(fixture().version3Fingerprint())
        assertEquals(fixture().version4Fingerprint(), fixture().localState().forVersion(4))
    }
    @Test fun invalidRedundantColumnsAndDuplicateIdentitiesAreRejected() {
        val source = fixture(); val row = source.vocabulary.single()
        for (invalid in listOf(source.copy(vocabulary = listOf(row.copy(identity = "false"))),
            source.copy(vocabulary = listOf(row.copy(revision = 4))), source.copy(vocabulary = listOf(row, row)))) {
            try { invalid.validate(); fail("Invalid vocabulary must be rejected") } catch (_: IllegalArgumentException) {}
        }
    }
}
