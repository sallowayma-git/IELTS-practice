package org.ielts.evo.android

import java.io.File
import java.util.zip.ZipEntry
import java.util.zip.ZipFile
import java.util.zip.ZipOutputStream
import org.ielts.evo.android.domain.*
import org.junit.Assert.*
import org.junit.Test

class BackupArchiveTest {
    private fun resource(name: String) = javaClass.classLoader!!.getResourceAsStream(name)!!.use { it.readBytes().toString(Charsets.UTF_8) }
    private fun fixture() = EvoJson.decodeFromString<BackupSnapshot>(resource("backup-v1-learning-data.json"))
    private fun rejects(block: () -> Unit) { try { block(); fail("Expected rejection") } catch (_: IllegalArgumentException) {} }

    @Test fun goldenArchivePreservesRawSnapshotsAndIndependentManifest() {
        val file = File.createTempFile("backup-test", ".zip")
        try {
            val snapshot = fixture()
            val manifest = BackupArchive.write(file, snapshot, "2026-12-23T00:02:00Z", "org.ielts.evo.android.debug", "0.2.0-beta.3", 4)
            val expectedPayload = resource("backup-v1-learning-data.json").trimEnd().removeSuffix("}") +
                ",\"setDrafts\":[],\"setAttempts\":[],\"mistakeSources\":[],\"mistakes\":[],\"reviewDrafts\":[],\"reviewAttempts\":[],\"vocabulary\":[],\"dictationDrafts\":[],\"dictationAttempts\":[],\"vocabularyStudy\":[]}"
            assertEquals(EvoJson.decodeFromString<BackupManifest>(resource("backup-v1-manifest.json")).copy(
                formatVersion = 6, databaseVersion = 7, payloadSha256 = BackupArchive.sha256(expectedPayload.toByteArray())), manifest)
            ZipFile(file).use { zip ->
                assertEquals(2, zip.size())
                val text = zip.getInputStream(zip.getEntry("learning-data.json")).use { it.readBytes().toString(Charsets.UTF_8) }
                assertEquals(expectedPayload, text)
                assertFalse(text.contains("displayPreferences"))
            }
            assertEquals(manifest, BackupArchive.verify(file))
        } finally { file.delete() }
    }

    @Test fun emptyDatabaseProducesCompleteEmptyArchive() {
        val file = File.createTempFile("backup-empty", ".zip")
        try {
            val manifest = BackupArchive.write(file, BackupSnapshot(emptyList(), emptyList(), emptyList(), emptyList()),
                "2026-12-23T00:02:00Z", "app", "test", 4)
            assertEquals(BackupCounts(0, 0, 0, 0), manifest.counts)
        } finally { file.delete() }
    }

    @Test fun malformedSnapshotsDuplicateIdsAndMismatchedColumnsFail() {
        val data = fixture()
        rejects { data.copy(drafts = data.drafts + data.drafts).validate() }
        rejects { data.copy(drafts = listOf(data.drafts.single().copy(draftJson = "{}"))).validate() }
        rejects { data.copy(attempts = listOf(data.attempts.single().copy(correct = 0.0))).validate() }
        rejects { data.copy(drafts = listOf(data.drafts.single().copy(revision = 8))).validate() }
    }

    @Test fun missingVersionsInvalidAnchorsAndChangedContentFail() {
        val data = fixture()
        rejects { data.copy(annotationVersions = emptyList()).validate() }
        rejects { data.copy(annotations = listOf(data.annotations.single().copy(quote = "wrong"))).validate() }
        rejects { data.copy(annotationVersions = data.annotationVersions.map { it.copy(id = "wrong") }).validate() }
        // The second version intentionally has no remaining annotation and is retained.
        assertEquals(2, data.counts().annotationVersions)
        data.validate()
    }

    @Test fun corruptedPayloadAndUnexpectedArchiveEntriesFail() {
        val file = File.createTempFile("backup-corrupt", ".zip")
        try {
            ZipOutputStream(file.outputStream()).use { zip ->
                for ((name, value) in listOf("manifest.json" to resource("backup-v1-manifest.json"), "learning-data.json" to "{}")) {
                    zip.putNextEntry(ZipEntry(name)); zip.write(value.toByteArray()); zip.closeEntry()
                }
            }
            rejects { BackupArchive.verify(file) }
            ZipOutputStream(file.outputStream()).use { zip -> zip.putNextEntry(ZipEntry("unexpected")); zip.closeEntry() }
            rejects { BackupArchive.verify(file) }
        } finally { file.delete() }
    }
}
