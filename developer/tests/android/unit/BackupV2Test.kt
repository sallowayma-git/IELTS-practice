package org.ielts.evo.android

import java.io.ByteArrayInputStream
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

class BackupV2Test {
    private val appId = "org.ielts.evo.android.debug"
    private fun text(name: String) = javaClass.classLoader!!.getResourceAsStream(name)!!.bufferedReader().use { it.readText() }
    private fun legacy() = EvoJson.decodeFromString<BackupSnapshot>(text("backup-v1-learning-data.json"))
    private fun fixture(): BackupSnapshot {
        val pack = EvoJson.decodeFromString<ReadingPack>(text("reading/pack.json"))
        val catalog = EvoJson.decodeFromString<ReadingSetCatalog>(text("reading/sets.json"))
        fun content(i: Int) = catalog.sets[i].let { d -> ReadingSetSnapshot(d, d.assetIds.map { id -> pack.assets.single { it.id == id } }) }
        fun draft(s: ReadingSetSnapshot) = SetDraft(s.definition.id, s.definition.id, "2026-12-27T00:00:00Z",
            s.assets.associate { it.id to SetPassageState(mapOf("q1" to listOf("原始 😀")), setOf("q1"), "q1") }, s.assets[1].id)
        val s = content(0); val d = draft(s)
        val a = ReadingSetScorer.score(content(1), draft(content(1)), "2026-12-27T01:00:00Z")
        return legacy().copy(setDrafts = listOf(BackupSetDraft(d.setId, d.id, d.revision, d.startedAt,
            "\n" + EvoJson.encodeToString(d) + " ", " " + EvoJson.encodeToString(s))),
            setAttempts = listOf(BackupSetAttempt(a.id, a.draft.setId, a.snapshot.definition.title, a.submittedAt,
                a.correct, a.total, a.draft.durationMs, "\n" + EvoJson.encodeToString(a))))
    }
    private fun exercise(block: suspend (File) -> Unit) = runBlocking {
        val directory = Files.createTempDirectory("backup-v2-test").toFile()
        try { block(directory) } finally { directory.walkBottomUp().forEach { it.delete() } }
    }

    @Test fun originalVersionTwoValidatesSixCategoriesThenBackfillsStoredMistakes() = exercise { directory ->
        val original = fixture()
        val payload = EvoJson.encodeToString(BackupV2Snapshot(original.drafts, original.attempts, original.annotationVersions,
            original.annotations, original.setDrafts, original.setAttempts)).toByteArray()
        val manifest = BackupManifest(formatVersion = 2, databaseVersion = 3, exportedAt = "2026-12-27T00:00:00Z",
            applicationId = appId, versionName = "0.3.0-beta.1", versionCode = 8, counts = original.counts(), payloadSha256 = BackupArchive.sha256(payload))
        val document = EvoJson.encodeToJsonElement(manifest).jsonObject
        val counts = JsonObject(document.getValue("counts").jsonObject.filterKeys {
            it in setOf("drafts", "attempts", "annotationVersions", "annotations", "setDrafts", "setAttempts") })
        val file = File(directory, "original-v2.zip")
        ZipOutputStream(file.outputStream()).use { zip ->
            for ((name, bytes) in listOf("manifest.json" to JsonObject(document + ("counts" to counts)).toString().toByteArray(), "learning-data.json" to payload)) {
                zip.putNextEntry(ZipEntry(name)); zip.write(bytes); zip.closeEntry()
            }
        }
        val restored = FileBackupImporter(File(directory, "staging"), BackupSource { file.inputStream() }, appId).prepare("v2")
        assertEquals(original.counts(), restored.manifest.counts)
        assertEquals(original.backfillMistakes(), restored.snapshot)
        assertTrue(restored.snapshot.mistakes.isNotEmpty())
        assertEquals(original.setAttempts, restored.snapshot.setAttempts)
        assertNotNull(restored.snapshot.version2Fingerprint())
    }

    @Test fun sixCategoriesRoundTripWithExactOriginalRecordJsonAndCurrentManifest() = exercise { directory ->
        val file = File(directory, "export.zip")
        val original = fixture()
        val manifest = BackupArchive.write(file, original, "2026-12-27T02:00:00Z", appId, "0.3.0-beta.1", 8)
        assertEquals(4, manifest.formatVersion); assertEquals(5, manifest.databaseVersion)
        assertEquals(BackupCounts(1, 1, 2, 1, 1, 1), manifest.counts)
        val importer = FileBackupImporter(File(directory, "staging"), BackupSource { file.inputStream() }, appId)
        val prepared = importer.prepare("source")
        assertEquals(original.canonical(), prepared.snapshot)
        assertEquals(original.setDrafts.single().draftJson, prepared.snapshot.setDrafts.single().draftJson)
        assertEquals(original.setAttempts.single().attemptJson, prepared.snapshot.setAttempts.single().attemptJson)
        importer.verify(prepared); importer.discard(prepared)
    }

    @Test fun malformedNewCategoriesCannotHideBehindValidChecksumsOrDefaults() = exercise { directory ->
        val original = fixture()
        val payload = EvoJson.parseToJsonElement(EvoJson.encodeToString(original)).jsonObject
        for ((i, invalid) in listOf(
            JsonObject(payload - "setDrafts"),
            JsonObject(payload + ("setAttempts" to JsonArray(emptyList()))),
            EvoJson.encodeToJsonElement(original.copy(setDrafts = original.setDrafts + original.setDrafts)),
            EvoJson.encodeToJsonElement(original.copy(setAttempts = original.setAttempts.map { it.copy(correct = 1.0) })),
        ).withIndex()) {
            val bytes = invalid.toString().toByteArray()
            val file = File(directory, "invalid-$i.zip")
            val manifest = BackupManifest(exportedAt = "2026-12-27T00:00:00Z", applicationId = appId,
                versionName = "0.3.0-beta.1", versionCode = 8, counts = original.counts(), payloadSha256 = BackupArchive.sha256(bytes))
            ZipOutputStream(file.outputStream()).use { zip ->
                for ((name, data) in listOf("manifest.json" to EvoJson.encodeToString(manifest).toByteArray(), "learning-data.json" to bytes)) {
                    zip.putNextEntry(ZipEntry(name)); zip.write(data); zip.closeEntry()
                }
            }
            val importer = FileBackupImporter(File(directory, "staging"), BackupSource { file.inputStream() }, appId)
            try { importer.prepare("invalid"); fail("Invalid complete replacement must fail before preview") } catch (_: BackupImportException) {}
        }
    }

    @Test fun legacyFingerprintMatchesIndependentOriginalSerializationAndNewDataChangesCurrentFingerprint() {
        val original = legacy().backfillMistakes()
        assertEquals("13d76ec53ca95a68131ff0c22ca38b42707f2b89eb3277e9db511dc02ed4dda0", original.legacyFingerprint())
        assertNotEquals(original.legacyFingerprint(), original.fingerprint())
        assertNull(fixture().legacyFingerprint())
        assertNotEquals(original.fingerprint(), fixture().fingerprint())
        val data = fixture()
        assertNotEquals(data.fingerprint(), data.copy(setDrafts = data.setDrafts.map { it.copy(updatedAt = "2026-12-27T02:00:00Z") }).fingerprint())
    }

    @Test fun preUpgradeJournalWithoutVersionRemainsReadable() = exercise { directory ->
        val file = File(directory, "journal.json")
        val before = requireNotNull(legacy().backfillMistakes().legacyFingerprint())
        file.writeText("{\"id\":\"old\",\"before\":\"$before\",\"after\":null}")
        val journal = FileRestoreJournal(file)
        assertEquals(1, journal.read()!!.fingerprintVersion)
        journal.begin(RestoreOperationRecord("v2", requireNotNull(fixture().backfillMistakes().version2Fingerprint()), fingerprintVersion = 2))
        assertEquals(2, journal.read()!!.fingerprintVersion)
        journal.begin(RestoreOperationRecord("v3", requireNotNull(fixture().version3Fingerprint()), fingerprintVersion = 3))
        assertEquals(3, journal.read()!!.fingerprintVersion)
        journal.begin(RestoreOperationRecord("new", fixture().fingerprint(), fingerprintVersion = 4))
        assertEquals(4, journal.read()!!.fingerprintVersion)
    }
}
