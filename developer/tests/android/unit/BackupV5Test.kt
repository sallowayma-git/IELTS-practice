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

class BackupV5Test {
    private val empty = BackupSnapshot(emptyList(), emptyList(), emptyList(), emptyList())
    private val at = "2026-12-30T00:00:00Z"
    private fun fixture(): BackupSnapshot {
        val vocabulary = VocabularyEntry("345279bc-7aa4-42ec-86ca-a5ffb6a42ac8", "café", "咖啡馆", "frozen note",
            createdAt = at, updatedAt = at)
        val voice = DictationVoice("engine", "English", "1", "en-GB", "en-GB")
        val draft = DictationDraft("c921cda9-1c0a-4292-9bba-053e92443955", DictationSelection.items(listOf(vocabulary)),
            listOf(DictationProgress()), voice, at, at).heard(voice).input(" CAFE\u0301 ")
        val final = draft.copy(id = "e661097f-aa11-491f-ae28-b17f492b1297").answered(false)
        val attempt = DictationAttempt(final.id, final.updatedAt, final)
        return empty.copy(dictationDrafts = listOf(BackupDictationDraft(draft.id, draft.revision, draft.updatedAt,
            "\n " + EvoJson.encodeToString(draft) + " \n")), dictationAttempts = listOf(BackupDictationAttempt(
            attempt.id, attempt.submittedAt, attempt.correct, attempt.total, final.durationMs,
            " " + EvoJson.encodeToString(attempt) + "\n")))
    }
    private fun exercise(block: suspend (File) -> Unit) = runBlocking {
        val directory = Files.createTempDirectory("backup-v5").toFile()
        try { block(directory) } finally { directory.walkBottomUp().forEach { it.delete() } }
    }
    private fun archive(file: File, payload: ByteArray, envelope: JsonObject) {
        ZipOutputStream(file.outputStream()).use { zip ->
            for ((name, bytes) in listOf("manifest.json" to envelope.toString().toByteArray(), "learning-data.json" to payload)) {
                zip.putNextEntry(ZipEntry(name)); zip.write(bytes); zip.closeEntry()
            }
        }
    }
    @Test fun allDictationSnapshotsRoundTripWithoutVocabularyOrInstalledVoices() = exercise { directory ->
        val source = fixture(); source.validate()
        val file = File(directory, "roundtrip.zip")
        val manifest = BackupArchive.write(file, source, at, "test", "0.3.0-beta.4", 11)
        assertEquals(6, manifest.formatVersion); assertEquals(7, manifest.databaseVersion)
        assertEquals(1, manifest.counts.dictationDrafts); assertEquals(1, manifest.counts.dictationAttempts)
        assertEquals(source, FileBackupImporter(File(directory, "staging"), BackupSource { file.inputStream() }, "test").prepare("file").snapshot)
    }
    @Test fun oldFormatFourHasExactlyElevenCategoriesAndFrozenJournalBytes() = exercise { directory ->
        val payload = EvoJson.encodeToString(empty.version4Snapshot()).toByteArray()
        val manifest = BackupManifest(formatVersion = 4, databaseVersion = 5, exportedAt = at, applicationId = "test",
            versionName = "0.3.0-beta.3", versionCode = 10, counts = empty.counts(), payloadSha256 = BackupArchive.sha256(payload))
        val document = EvoJson.encodeToJsonElement(manifest).jsonObject
        val counts = JsonObject(document.getValue("counts").jsonObject - setOf("dictationDrafts", "dictationAttempts", "vocabularyStudy"))
        val file = File(directory, "legacy.zip"); archive(file, payload, JsonObject(document + ("counts" to counts)))
        val restored = FileBackupImporter(File(directory, "stage"), BackupSource { file.inputStream() }, "test").prepare("old")
        assertEquals(empty, restored.snapshot)
        assertEquals(BackupArchive.sha256(payload), empty.localState().forVersion(4))
        assertNotEquals(empty.version4Fingerprint(), empty.fingerprint())
        for (version in 1..4) assertNull(fixture().localState().forVersion(version))
        val current = fixture()
        assertEquals(current.version5Fingerprint(), current.localState().forVersion(5))
    }
    @Test fun draftAttemptOverlapAndRedundantScoreTamperingAreRejected() {
        val source = fixture()
        for (invalid in listOf(source.copy(dictationDrafts = source.dictationDrafts + source.dictationDrafts),
            source.copy(dictationDrafts = source.dictationDrafts.map { it.copy(revision = 0) }),
            source.copy(dictationAttempts = source.dictationAttempts.map { it.copy(correct = 0) }),
            source.copy(dictationDrafts = source.dictationDrafts.map { it.copy(id = source.dictationAttempts.single().id) })))
            assertTrue(runCatching { invalid.validate() }.isFailure)
    }
    @Test fun missingDictationCategoryCannotBeDefaultedByTheCurrentImporter() = exercise { directory ->
        val source = fixture()
        val payload = JsonObject(EvoJson.encodeToJsonElement(source).jsonObject - "dictationDrafts").toString().toByteArray()
        val manifest = BackupManifest(exportedAt = at, applicationId = "test", versionName = "test", versionCode = 11,
            counts = source.counts(), payloadSha256 = BackupArchive.sha256(payload))
        val file = File(directory, "invalid.zip"); archive(file, payload, EvoJson.encodeToJsonElement(manifest).jsonObject)
        assertTrue(runCatching { FileBackupImporter(File(directory, "stage"), BackupSource { file.inputStream() }, "test").prepare("bad") }.isFailure)
    }
}
