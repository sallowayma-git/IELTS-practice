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

class BackupV6Test {
    private val at = "2026-12-31T00:00:00Z"
    private val empty = BackupSnapshot(emptyList(), emptyList(), emptyList(), emptyList())
    private val entry = VocabularyEntry("8a2586c8-7773-4e8b-ae24-0dfe086938cf", "word", "meaning", "note", createdAt = at, updatedAt = at)
    private val lookup = VocabularyStudyRecord("a3b48c26-c031-47f9-8ed5-4dcbaf6a97bb", "lookup", lookupKey = "word",
        startedAt = at, updatedAt = at, durationMs = 8000, revision = 2)
    private fun fixture() = empty.copy(vocabulary = listOf(BackupVocabulary(entry.id, entry.identity, at, at, 0,
        "\n " + EvoJson.encodeToString(entry) + " \n")), vocabularyStudy = listOf(lookup,
        lookup.copy(id = "fae88376-6df9-454f-b4aa-9f06a4071db0", kind = "saved", entryId = entry.id, lookupKey = null))).canonical()
    private fun exercise(block: suspend (File) -> Unit) = runBlocking {
        val root = Files.createTempDirectory("backup-v6").toFile()
        try { block(root) } finally { root.walkBottomUp().forEach { it.delete() } }
    }
    private fun archive(file: File, payload: ByteArray, manifest: JsonObject) {
        ZipOutputStream(file.outputStream()).use { zip ->
            for ((name, bytes) in listOf("manifest.json" to manifest.toString().toByteArray(), "learning-data.json" to payload)) {
                zip.putNextEntry(ZipEntry(name)); zip.write(bytes); zip.closeEntry()
            }
        }
    }
    @Test fun timingAndRawVocabularyRoundTripInFourteenCategoryArchive() = exercise { root ->
        val snapshot = fixture(); val file = File(root, "current.zip")
        val manifest = BackupArchive.write(file, snapshot, at, "test", "0.3.0-beta.5", 12)
        assertEquals(6, manifest.formatVersion); assertEquals(7, manifest.databaseVersion)
        assertEquals(2, manifest.counts.vocabularyStudy)
        val restored = FileBackupImporter(File(root, "staged"), BackupSource { file.inputStream() }, "test").prepare("current")
        assertEquals(snapshot, restored.snapshot)
        assertEquals(snapshot.fingerprint(), restored.snapshot.fingerprint())
    }
    @Test fun exactFormatFiveImportHasEmptyTimingAndFrozenFingerprint() = exercise { root ->
        val source = fixture().copy(vocabularyStudy = emptyList())
        val payload = EvoJson.encodeToString(source.version5Snapshot()).toByteArray()
        val manifest = BackupManifest(formatVersion = 5, databaseVersion = 6, exportedAt = at, applicationId = "test",
            versionName = "0.3.0-beta.4", versionCode = 11, counts = source.counts(), payloadSha256 = BackupArchive.sha256(payload))
        val document = EvoJson.encodeToJsonElement(manifest).jsonObject
        val counts = JsonObject(document.getValue("counts").jsonObject - "vocabularyStudy")
        val file = File(root, "old.zip"); archive(file, payload, JsonObject(document + ("counts" to counts)))
        val restored = FileBackupImporter(File(root, "staged"), BackupSource { file.inputStream() }, "test").prepare("old")
        assertEquals(source, restored.snapshot); assertEquals(0, restored.manifest.counts.vocabularyStudy)
        assertEquals(BackupArchive.sha256(payload), restored.snapshot.localState().forVersion(5))
    }
    @Test fun duplicateOrDanglingTimingCannotPassValidation() {
        val source = fixture()
        for (invalid in listOf(source.copy(vocabulary = emptyList()), source.copy(vocabularyStudy = source.vocabularyStudy + lookup),
            source.copy(vocabularyStudy = listOf(lookup.copy(durationMs = -1))),
            source.copy(vocabularyStudy = listOf(lookup.copy(kind = "saved")))))
            assertTrue(runCatching { invalid.validate() }.isFailure)
    }
    @Test fun missingTimingAndFutureVersionAreRejectedBeforePreview() = exercise { root ->
        val source = fixture()
        for (future in listOf(false, true)) {
            val payload = (if (future) EvoJson.encodeToJsonElement(source) else
                JsonObject(EvoJson.encodeToJsonElement(source).jsonObject - "vocabularyStudy")).toString().toByteArray()
            val manifest = BackupManifest(formatVersion = if (future) 7 else 6, exportedAt = at, applicationId = "test",
                versionName = "test", versionCode = 12, counts = source.counts(), payloadSha256 = BackupArchive.sha256(payload))
            val file = File(root, "$future.zip"); archive(file, payload, EvoJson.encodeToJsonElement(manifest).jsonObject)
            assertTrue(runCatching { FileBackupImporter(File(root, "staged-$future"), BackupSource { file.inputStream() }, "test").prepare("invalid") }.isFailure)
        }
    }
}
